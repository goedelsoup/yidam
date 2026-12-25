//! MCP tools — retrieval and traversal over the domain computer.

use serde_json::{json, Value};

use super::refusal::{Code, Refusal};
use super::resources::has_open_claim;
#[cfg(feature = "vector-read")]
use super::Retrieval;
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
        "retrieve" => retrieve(state, args),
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

pub(super) fn retrieve(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
    // The class argument, resolved once: by name, else by alias (RFC-0076 §5). Resolved here
    // rather than inside the answer so the response can say how, whichever arm answered.
    let class_filter = args["class"].as_str();
    let resolved = super::absence::resolve_class_filter(state, class_filter);
    let mut answer = match &resolved {
        Ok(class) => retrieve_answer(state, args, class.as_ref().map(|c| c.name.as_str()))?,
        // Validated BEFORE anything is searched. A filter naming no declared class cannot
        // produce a true negative, so running the search and reporting the emptiness would be
        // reporting a typo as a fact about the corpus — the failure `query`'s `unknown-class`
        // exists to prevent, which this tool committed for as long as it took a `class` and
        // never read it.
        Err(rejection) => {
            args["query"]
                .as_str()
                .ok_or_else(|| Code::InvalidArgument.refuse("query is required"))?;
            body(
                state.retrieval.degraded_reason(),
                Vec::new(),
                Some(rejection.to_json()),
                None,
                false,
            )
        }
    };
    // Which index the vector answer came from (contract 0.37.0, RFC-0069), on every arm, and
    // null whenever the answer was keyword search. Set here rather than in `body` because it
    // follows from `degraded` alone, and `body` already decided that.
    let vector = answer["degraded"] == Value::Bool(false);
    answer["index_source"] = json!(state.index_source.filter(|_| vector));
    // The argument as given when it reached its class through an alias, and null otherwise
    // (contract 0.45.0): present on every response, the convention `rejected` and `absence`
    // follow here. A caller that asked for `company` and is answered about `organization`
    // learns why from the answer rather than from the rows' `class`.
    answer["class_resolved_from"] = json!(resolved.ok().flatten().and_then(|c| c.from));
    if let Some(query) = args["query"].as_str() {
        with_matched_aliases(state, query, &mut answer);
        let whole = args["text"].as_str() == Some("passage");
        with_snippets(query, whole, &mut answer);
    }
    Ok(answer)
}

/// How many characters a snippet holds, ellipses aside (#2441).
const SNIPPET_CHARS: usize = 320;

/// Each row's `text` cut to a snippet around the query, unless the caller asked for the whole
/// passage, and `snippet` on every row saying whether it was (#2441).
///
/// **Ranking is what `retrieve` is for, and the passage is what made it expensive.** Measured
/// over 464 calls, the median answer was ~11 KB, and a caller wanting a node whole reads it
/// with `get_node` anyway. A passage is cut only where `get_node` can open its node: a row from
/// another corpus sharing the index (`corpus` non-null) keeps its passage, because its text is
/// all a reader of it gets.
fn with_snippets(query: &str, whole: bool, answer: &mut Value) {
    let Some(rows) = answer["results"].as_array_mut() else {
        return;
    };
    for row in rows {
        let openable = row["corpus"].is_null();
        let cut = match row["text"].as_str() {
            Some(text) if openable && !whole => snippet(text, query),
            _ => None,
        };
        row["snippet"] = json!(cut.is_some());
        if let Some(cut) = cut {
            row["text"] = json!(cut);
        }
    }
}

/// `text` cut to [`SNIPPET_CHARS`] around the first word of `query` it contains, or `None`
/// where it is no longer than that and is returned whole.
///
/// The window opens a third of its width before the match, so the match is read in its
/// sentence, and at the text's start when no query word of three or more characters occurs.
/// Each cut end moves to a word boundary and is marked `…`, so a reader can tell a snippet
/// from a passage that happens to be short.
fn snippet(text: &str, query: &str) -> Option<String> {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= SNIPPET_CHARS {
        return None;
    }
    // One char per char, so an index into this is an index into `chars`.
    let folded: Vec<char> = chars
        .iter()
        .map(|c| c.to_lowercase().next().unwrap_or(*c))
        .collect();
    let at = query
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3)
        .filter_map(|w| {
            let w: Vec<char> = w.chars().flat_map(char::to_lowercase).collect();
            folded.windows(w.len()).position(|win| win == w.as_slice())
        })
        .min()
        .unwrap_or(0);
    let mut start = at.saturating_sub(SNIPPET_CHARS / 3);
    if start > 0 {
        // Forward to the start of a word, never past the match.
        start = (start..at)
            .find(|&i| chars[i - 1].is_whitespace())
            .unwrap_or(start);
    }
    let mut end = (start + SNIPPET_CHARS).min(chars.len());
    if end < chars.len() {
        // Back to the end of a word, unless the window holds no space to back to.
        if let Some(i) = (start + 1..end).rev().find(|&i| chars[i].is_whitespace()) {
            end = i;
        }
    }
    let body: String = chars[start..end].iter().collect::<String>();
    let body = body.trim();
    Some(format!(
        "{}{body}{}",
        if start > 0 { "…" } else { "" },
        if end < chars.len() { "…" } else { "" }
    ))
}

/// `matched_alias` on every row of `answer`, whichever arm ranked them: set after ranking,
/// so it moves no row.
fn with_matched_aliases(state: &ServerState, query: &str, answer: &mut Value) {
    if let Some(rows) = answer["results"].as_array_mut() {
        for row in rows {
            row["matched_alias"] = matched_alias(state, query, row);
        }
    }
}

/// The alias a hit is named by, when the whole query is one of its aliases (RFC-0076 §5).
///
/// `{"name", "kind"?}`, the entry as written; null when no alias of the hit equals the query
/// under [`crate::corpus::fold_label`]. **Whole-query equality, and nothing looser**: a query
/// that merely contains an alias, or an alias that contains the query, reports nothing. It
/// says why a hit whose label does not read like the query was found; it moves no row.
///
/// A hit whose label is the query reports nothing new, and needs no test of its own: an alias
/// equal to the label is one the lint reports and [`node_aliases`] does not keep. A row with
/// no node behind it — a foreign corpus's, a catalog source's — has no aliases here to match.
fn matched_alias(state: &ServerState, query: &str, row: &Value) -> Value {
    let folded = crate::corpus::fold_label(query);
    if folded.is_empty() {
        return Value::Null;
    }
    row["id"]
        .as_str()
        .and_then(|id| find_any_node(state, id))
        .and_then(|n| {
            node_aliases(state, n)
                .into_iter()
                .find(|a| a.folded == folded)
        })
        .map_or(Value::Null, |a| a.to_json())
}

/// The aliases `n` declares that add a name, as the lint keeps them (RFC-0076 §1, §4).
///
/// Its own `aliases:`, then the values of the properties its class names in
/// `alias_properties:`. A dependency's node is read against no class: its class is its own
/// corpus's, and this server holds only this repository's ontology (RFC-0076 §8), so a
/// dependency node's own `aliases:` is all it is served with.
fn node_aliases(state: &ServerState, n: &super::Node) -> Vec<crate::corpus::KeptAlias> {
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

fn retrieve_answer(
    state: &ServerState,
    args: &Value,
    class_filter: Option<&str>,
) -> Result<Value, Refusal> {
    let query = args["query"]
        .as_str()
        .ok_or_else(|| Code::InvalidArgument.refuse("query is required"))?;
    let k = args["k"].as_u64().unwrap_or(5).max(1) as usize;
    // A predicate over declared date and number properties, in `query`'s grammar (#1029).
    // Read before anything runs and checked after the names are: a `where` naming an
    // undeclared property is the caller being wrong in the same way a `class` naming an
    // undeclared class is, and is reported the same way, under `query`'s code for it.
    let where_text = match &args["where"] {
        Value::Null => None,
        Value::String(text) => Some(text.as_str()),
        _ => return Err(Code::InvalidArgument.refuse("where must be a string")),
    };

    // The same argument one field over. A corpus named by a nickname this repository never
    // declared, or by something that is not a genesis hash, cannot be searched — and the
    // answer would come back a plausible `results: []` about the corpora that *were*
    // recognised. Resolved in every build, for the reason `ServerState::corpus_aliases`
    // gives: whether a name is a name does not depend on how this binary was compiled.
    let named: &[Value] = args["corpora"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let mut across = Vec::with_capacity(named.len());
    for name in named {
        let Some(name) = name.as_str() else {
            return Err(Code::InvalidArgument.refuse("corpora must be an array of strings"));
        };
        match state.corpus_aliases.id_of(name) {
            Some(id) => across.push(id),
            None => {
                return Ok(body(
                    state.retrieval.degraded_reason(),
                    Vec::new(),
                    Some(super::absence::unknown_corpus(state, name).to_json()),
                    None,
                    false,
                ))
            }
        }
    }
    let bound = match where_text {
        None => None,
        Some(text) => match super::bound::Bound::parse(state, text, class_filter) {
            Ok(bound) => Some(bound),
            Err(rejection) => {
                return Ok(body(
                    state.retrieval.degraded_reason(),
                    Vec::new(),
                    Some(rejection.to_json()),
                    None,
                    false,
                ))
            }
        },
    };

    #[cfg(feature = "vector-read")]
    {
        // One filter, whichever backend answers it. The class test is the pushable half — a
        // remote index applies it during the search rather than after, so `k` counts rows
        // the caller asked for either way. A `where` narrows the classes the same way
        // (`query`'s `*` rule) and adds the residual: the comparison over the row's
        // `properties` column, applied before the `k` cut so that `k` still counts rows the
        // caller asked for (#1029).
        let filter = match &bound {
            Some(bound) => crate::retrieval::Filter::classes(&bound.classes()),
            None => crate::retrieval::Filter::class(class_filter),
        };
        // How many rows the class half admitted and how many the predicate did — the
        // denominator `predicate-unsatisfied` reports. A `Cell` because `search` takes the
        // residual as `Fn`, and counting is the whole reason it is not `|_| true` any more.
        let evaluated = std::cell::Cell::new(0usize);
        let admitted = std::cell::Cell::new(0usize);
        #[cfg_attr(not(feature = "s3-vectors"), allow(unused_mut))]
        let mut spanned = false;
        // Whether this answer fuses the keyword arm in. Only the local index does: a remote
        // one spans corpora whose nodes this process never loaded, so there is no keyword
        // arm over the same candidates to fuse with, and it answers by its own cut.
        let mut fused = false;
        let searched = match &state.retrieval {
            Retrieval::Vector(index) => {
                if bound.is_some() && !index.properties_indexed {
                    return Ok(body(
                        None,
                        Vec::new(),
                        Some(super::bound::unindexed().to_json()),
                        None,
                        false,
                    ));
                }
                // Uncut, because the fusion below needs the whole ordering: a node this arm
                // ranks just past `k` is exactly the one an exact-token match can lift into
                // it (#1672). The scan scores every admitted row whatever `k` is, so this
                // costs a sort, not a search.
                fused = true;
                Some(
                    crate::retrieval::vector::search(index, query, usize::MAX, &filter, |hit| {
                        match &bound {
                            // A dependency's row is asked of the dependency's ontology, and a
                            // row its own corpus never narrowed to was not asked at all (#2333).
                            Some(bound) => match bound.admits_row(
                                hit.origin.as_deref(),
                                &hit.class,
                                hit.properties.as_deref(),
                            ) {
                                Some(holds) => {
                                    evaluated.set(evaluated.get() + 1);
                                    if holds {
                                        admitted.set(admitted.get() + 1);
                                    }
                                    holds
                                }
                                None => false,
                            },
                            None => true,
                        }
                    })
                    .map_err(internal)?,
                )
            }
            #[cfg(feature = "s3-vectors")]
            Retrieval::Remote(remote) => {
                // A remote index carries no `properties` column — `index_push` does not
                // forward it, deliberately — so a `where` is refused rather than answered
                // over rows it cannot read (#1029).
                if bound.is_some() {
                    return Ok(body(
                        None,
                        Vec::new(),
                        Some(super::bound::remote().to_json()),
                        None,
                        false,
                    ));
                }
                // This corpus and the ones named, which is the only place a search can reach
                // a corpus that is not on this disk (#835). A local index holds this corpus
                // and the dependencies installed under it (#2333) and nothing a caller could
                // name with `across`, so the arm above cannot span whatever it was asked — and
                // reports `local`, exactly as `query --across` does against a repository with
                // no dependencies installed.
                let corpora = remote.corpora(&across);
                spanned = corpora.is_across();
                Some(
                    crate::retrieval::remote::search(remote, query, k, &corpora, &filter, |_| true)
                        .map_err(internal)?,
                )
            }
            _ => None,
        };

        if let Some(searched) = searched {
            // Anything but hits is the same answer this tool gives a corpus with no index —
            // keyword search — under whichever reason says why the good answer is unavailable.
            let hits = match searched {
                crate::retrieval::Searched::Hits(hits) => hits,
                // The index was built in a different vector space than this binary embeds
                // into, so scoring against its rows would return plausible, wrong rankings.
                crate::retrieval::Searched::SpaceMismatch => {
                    return Ok(keyword_retrieve(
                        state,
                        query,
                        k,
                        class_filter,
                        bound.as_ref().map(|b| (b, where_text.unwrap_or_default())),
                        Some(crate::retrieval::STALE_CONTRACT),
                    ))
                }
                #[cfg(feature = "s3-vectors")]
                crate::retrieval::Searched::Unavailable(_why) => {
                    return Ok(keyword_retrieve(
                        state,
                        query,
                        k,
                        class_filter,
                        bound.as_ref().map(|b| (b, where_text.unwrap_or_default())),
                        Some(crate::retrieval::REMOTE_UNAVAILABLE),
                    ))
                }
                // No query could be embedded — the model is not cached and could not be
                // fetched (#1516). Keyword search needs no model, so it still answers.
                crate::retrieval::Searched::ModelUnavailable(_why) => {
                    return Ok(keyword_retrieve(
                        state,
                        query,
                        k,
                        class_filter,
                        bound.as_ref().map(|b| (b, where_text.unwrap_or_default())),
                        Some(crate::retrieval::MODEL_UNAVAILABLE),
                    ))
                }
            };
            // An index that admitted no row keeps the answer it always gave — empty, with the
            // class diagnosis below — rather than fusing into a keyword answer that would hide
            // a stale or partial index behind results.
            let results: Vec<Value> = if fused && !hits.is_empty() {
                fused_results(
                    state,
                    query,
                    k,
                    class_filter,
                    bound.as_ref().map(|b| (b, where_text.unwrap_or_default())),
                    &hits,
                )
            } else {
                hits.iter().map(|r| vector_result(state, r)).collect()
            };
            let absent = results.is_empty().then(|| match where_text {
                // The class half admitted rows and the predicate refused every one: a fact
                // about the values, reported as one. With nothing admitted at all the
                // predicate was never asked, and the class diagnosis is the true one.
                Some(text) if evaluated.get() > 0 && admitted.get() == 0 => {
                    super::absence::predicate_unsatisfied(text, evaluated.get()).to_json()
                }
                _ => super::absence::diagnose(state, query, class_filter, true).to_json(),
            });
            return Ok(body(None, results, None, absent, spanned));
        }
    }
    Ok(keyword_retrieve(
        state,
        query,
        k,
        class_filter,
        bound.as_ref().map(|b| (b, where_text.unwrap_or_default())),
        state.retrieval.degraded_reason(),
    ))
}

/// One row of the vector path's answer, rendered.
///
/// A named function rather than a closure in the loop because the shape is what the contract
/// freezes, and a test has to be able to hold one row against another without standing up a
/// remote index — which is the one thing no test in this repository can do.
///
/// **Ungated, though only a `vector-read` build calls it.** It is a function of a
/// [`crate::retrieval::Hit`], which is ungated for this reason exactly: the build CI compiles
/// on a pull request is the light one, and the foreign-row branch — the whole of #835's
/// rendering — would otherwise live in the build nothing checks until main.
#[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
fn vector_result(state: &ServerState, r: &crate::retrieval::Hit) -> Value {
    json!({
        // Present on both arms now. `retrieve` finds and `get_node` reads, and the handle
        // between them was on the DEGRADED path and absent from the good one — a corpus that
        // built an index got results it could not follow (#425). `find_node` tolerating a full
        // repo path made it work by accident; that is a tolerance in the resolver, not a
        // promise of this shape, and no case asserted it.
        //
        // Null rather than absent when a row resolves to no node — a catalog source, or an
        // index built before a file moved — following the convention `origin` sets one arm
        // over: a client testing the key must not have to distinguish "unfollowable" from "a
        // server too old to say".
        //
        // Resolved through `find_node`, which is what `get_node` resolves with. That is the
        // point: an id produced by one and rejected by the other is the affordance this fixes,
        // so they answer from one function rather than from two that agree today. It already
        // tolerates this exact path form — the tolerance #425 notes was doing the work by
        // accident, now load-bearing on purpose and asserted below.
        //
        // **A dependency's row is never resolved through `find_node`** (#2333). Its path
        // ends in `corpus/<class>/<name>.yml` like a local one, and the fallback in that
        // function would hand back this repository's node of the same `class/name` — the
        // wrong corpus's node, under an id that says so of nothing. `hit_node` asks the
        // dependency's own nodes, by package, and the id is `pkg::class/name`: the id the
        // keyword arm gives the same node, and one `get_node` returns.
        //
        // **A row from another corpus is named by the grammar, not by this resolver** (#835).
        // `find_node` knows one repository, which is the right answer for a local row and no
        // answer at all for a row that came out of a shared vector index: there is no file
        // here to resolve and no node to return. RFC-0032 is what such a thing is written in,
        // so the id is `yidam://<corpus>/node/<class>/<name>`, rendered by the one renderer,
        // and it is an **identifier rather than a handle** — `get_node` cannot fetch it,
        // because the corpus it names is not installed here. That is what `corpus` below is
        // for: a client can see which rows are followable without parsing anything.
        "id": match &r.corpus {
            Some(corpus) => foreign_reference(corpus, &r.path),
            None => hit_node(state, r).map(|n| n.qualified_id()),
        },
        "path": r.path,
        // The installed dependency this row's node belongs to, null for this repository's
        // own — the key the keyword arm has always carried, with the same meaning, now that
        // a local index holds a dependency's rows (#2333). Present on every row of both arms,
        // so "whose claim is this" is one test whichever arm answered.
        "origin": r.origin,
        // Which corpus in a shared vector index this row came from, null for this one.
        //
        // Not `origin`, which names an installed dependency: those nodes were read off this
        // disk and `get_node` returns them. A corpus sharing an index is not installed, and
        // one word for both would say a row is fetchable when it is not.
        "corpus": r.corpus,
        "class": r.class,
        "label": r.label,
        // The passage that scored, not the node's opening (RFC-0060 §2.3). A node longer than
        // one passage is several rows, and the reader keeps its best; `passage` says which.
        "text": r.text,
        "passage": r.passage,
        "score": r.score,
        // Whether that `text` is all of it. Only a remote index can say no: S3 Vectors caps
        // per-vector metadata at 40 KB and the push cuts `text` to fit, flagging the row. The
        // flag made the whole trip and this renderer dropped it, so a half-read source came
        // back looking exactly like a whole one (#853).
        //
        // Present and false rather than absent, the convention `origin` and `degraded_reason`
        // already follow here: a client testing this key must not have to distinguish "whole"
        // from "a server too old to say".
        "truncated": r.truncated,
    })
}

/// The node a row of the local index is a passage of, or `None` when it resolves to none — a
/// catalog source, a file that moved since the build, a dependency since removed.
///
/// **Whose row it is decides which nodes are asked.** A row carrying `origin` is looked up
/// among that package's nodes and nowhere else, by the id its path spells under the
/// dependency's corpus root; a row without one is this repository's and resolves as
/// `get_node` resolves. One function, because `vector_result` names a row's `id` with it and
/// `fused_results` keys a row by it, and two that agreed today are how a dependency's row
/// would come to fuse with a local node tomorrow.
#[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
fn hit_node<'a>(state: &'a ServerState, hit: &crate::retrieval::Hit) -> Option<&'a super::Node> {
    let Some(pkg) = hit.origin.as_deref() else {
        return find_node(state, &hit.path);
    };
    let id = hit
        .path
        .strip_prefix(&format!(".yidam/tonpa/{pkg}/corpus/"))?
        .strip_suffix(".yml")?;
    state.installed_node(pkg, id)
}

/// A row from another corpus, named in the grammar RFC-0032 specifies.
///
/// `None` where the path names nothing the grammar has a kind for. That is a real case and it
/// is left null rather than guessed at: a corpus may index a file this repository's layout
/// says nothing about, and a reference invented for it would be an identifier nobody could
/// resolve — the per-surface improvisation RFC-0032 §1 diagnoses, reintroduced here.
///
/// The authority is the corpus's genesis hash and not the nickname the caller may have used
/// to ask. A nickname is chosen by whichever repository declared it (§4.5), so an identifier
/// built on one would name a different thing depending on who was reading.
#[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
fn foreign_reference(corpus: &str, path: &str) -> Option<String> {
    crate::paths::reference_of_path(Some(corpus), std::path::Path::new(path))
        .as_ref()
        .map(yidam_core::uri::render_reference)
}

/// The `retrieve` response, around whichever path produced the results.
///
/// One function for both arms. The two halves of the `degraded` convention used to live in
/// different files, and the present-and-null half lived in the module the degradable build
/// does not compile — so the shape a light build owed was written where a light build could
/// not read it.
fn body(
    reason: Option<&'static str>,
    results: Vec<Value>,
    rejected: Option<Value>,
    absence: Option<Value>,
    across: bool,
) -> Value {
    json!({
        "degraded": reason.is_some(),
        // WHAT HAPPENED, NOT WHAT WAS ASKED — `query`'s rule for the same word, and the same
        // reason. A call naming other corpora against a server with no shared index reads
        // `local`, which is not an error and must not be reported as one: it is what a
        // caller needs in order to tell "nothing there said anything" from "nothing was
        // asked". Only a remote index can make it `across`.
        "scope": if across { "across" } else { "local" },
        // *Why* degraded, not just that it is. The bare boolean made two different
        // repositories look identical: one that never built an index, and one whose index
        // this binary cannot read. Both are keyword search; only one is fixed by indexing.
        //
        // Present and null when not degraded, the same convention `origin` follows: a client
        // testing the key must not have to distinguish "not degraded" from "a server too old
        // to say why".
        "degraded_reason": reason,
        // A REJECTION IS NOT AN ABSENCE. `rejected` says the caller's filter is wrong;
        // `absence` says the filter is right and the search came back quiet. At most one is
        // non-null, and both are present always — a client testing a key must not have to
        // distinguish "nothing to report" from "a server too old to report it", which is the
        // convention `degraded_reason` and `origin` already follow here.
        "rejected": rejected,
        // Null exactly when `results` is non-empty. An answer that returned rows is not
        // absent and has nothing to explain.
        "absence": absence,
        "results": results,
    })
}

/// The keyword arm's ordering, before any cut.
///
/// Every candidate the class half and the `where` admitted, BM25-scored, best first. Split
/// out of [`keyword_retrieve`] so the fused answer reads the keyword arm through the same
/// function the degraded one does — one candidate set, one scorer, one tie-break (#1672).
struct KeywordRanking<'s> {
    /// Every node some term matched, best first and uncut.
    scored: Vec<(&'s super::Node, f32)>,
    /// How many candidates the scorer was asked about, matched or not.
    candidates: usize,
    /// How many nodes the `where` was asked of — `predicate-unsatisfied`'s denominator.
    evaluated: usize,
}

fn keyword_ranking<'s>(
    state: &'s ServerState,
    query: &str,
    class_filter: Option<&str>,
    bound: Option<(&super::bound::Bound, &str)>,
) -> KeywordRanking<'s> {
    // Local nodes first, then every installed dependency's. Retrieval is the one surface a
    // dependency is allowed on: an agent asking "what is known about X" should be told when
    // the answer lives in a corpus this repository merely cites, not have it withheld — and
    // each result says whose it is, so it can never be mistaken for this repository's claim.
    //
    // A query's similarity anchor does *not* get this reach — see `query::anchor`. The
    // difference is the whole reason the scorer is shared and the candidate set is not.
    //
    // TWO PASSES, because BM25 is not a property of one node: a term's weight is how rare it
    // is across the set scanned, and a node's length only means something against the set's
    // mean. The first pass composes every candidate's text and the second scores it. The
    // fraction this replaced needed only the node in front of it, which is exactly why it
    // could not order an answer (#1026).
    // The `where` runs here as a candidate filter, before the scoring — the same place the
    // vector arm applies it (before the `k` cut) and for the same reason: `k` counts rows
    // the caller asked for. It reads the node the query evaluator reads (#1029).
    let mut evaluated = 0usize;
    let candidates: Vec<(&super::Node, String)> = state
        .nodes
        .iter()
        .chain(state.dep_nodes.iter())
        .filter(|n| class_filter.is_none_or(|c| n.class == c))
        .filter(|n| match bound {
            Some((bound, _)) => match bound.admits_node(state, n) {
                Some(holds) => {
                    evaluated += 1;
                    holds
                }
                None => false,
            },
            None => true,
        })
        .map(|n| {
            let haystack = format!("{} {} {}", n.label, n.description, n.content).to_lowercase();
            (n, haystack)
        })
        .collect();
    // Over the candidates and not over `state.nodes`: the class filter has already run, so a
    // `--class` call weights its terms against the class it is searching rather than against a
    // corpus it will not return from.
    let bm25 = crate::retrieval::Bm25::over(query, candidates.iter().map(|(_, h)| h.as_str()));
    let mut scored: Vec<(&super::Node, f32)> = candidates
        .iter()
        .filter_map(|(n, haystack)| bm25.score(haystack).map(|score| (*n, score)))
        .collect();
    // Ties break on the qualified id, not the bare one: two corpora may hold the same
    // `class/name`, and ordering that cannot tell them apart is not deterministic.
    scored.sort_by(|a, b| {
        b.1.total_cmp(&a.1)
            .then_with(|| a.0.qualified_id().cmp(&b.0.qualified_id()))
    });
    KeywordRanking {
        scored,
        candidates: candidates.len(),
        evaluated,
    }
}

/// One row of the keyword arm's answer, rendered, at whichever score the caller ranked it by.
fn keyword_row(n: &super::Node, score: f32) -> Value {
    json!({
        "id": n.qualified_id(),
        "path": match &n.origin {
            Some(pkg) => format!(".yidam/tonpa/{pkg}/corpus/{}.yml", n.id),
            None => format!(".yidam/corpus/{}.yml", n.id),
        },
        // Always present, and null for this repository's own nodes rather than absent:
        // a consumer testing for the key must not have to distinguish "local" from "an
        // older server that never said".
        "origin": n.origin,
        // Always null on this path, and it is an answer rather than a filler. Keyword
        // search reads the nodes this process loaded — this repository's and its
        // installed dependencies' — and a corpus that merely shares a vector index is
        // neither. Only `vector_result` can say otherwise.
        "corpus": Value::Null,
        "class": n.class,
        "label": n.label,
        "text": n.description,
        // Zero, and an answer: keyword search scores the whole node, so the passage it
        // returns is the node's first and only one. Present on both arms, as `truncated`
        // is, so a client testing the key never meets an arm that lacks it.
        "passage": 0,
        "score": score,
        // Always false on this path, and it is an answer rather than a filler. Keyword
        // search reads nodes out of the model this process loaded, so its `text` is the
        // node's own `description` and there is no ceiling anywhere between the file and
        // this line. Only a remote index can cut a row; see `vector_result`.
        "truncated": false,
    })
}

/// Fallback when no vector index exists: case-insensitive term matching over label,
/// description, and body, ranked by BM25 over the candidates scanned.
fn keyword_retrieve(
    state: &ServerState,
    query: &str,
    k: usize,
    class_filter: Option<&str>,
    bound: Option<(&super::bound::Bound, &str)>,
    reason: Option<&'static str>,
) -> Value {
    let ranking = keyword_ranking(state, query, class_filter, bound);
    let results: Vec<Value> = ranking
        .scored
        .iter()
        .take(k)
        .map(|(n, score)| keyword_row(n, *score))
        .collect();

    let absent = results.is_empty().then(|| match bound {
        // The predicate was asked of every candidate the class half admitted and refused
        // them all. See the vector arm: a fact about the values, reported as one.
        Some((_, text)) if ranking.evaluated > 0 && ranking.candidates == 0 => {
            super::absence::predicate_unsatisfied(text, ranking.evaluated).to_json()
        }
        // The predicate admitted candidates and the words matched none of them. The count
        // is the candidates', not the class's: those are the nodes that were searched.
        Some(_) if ranking.candidates > 0 && !crate::retrieval::terms(query).is_empty() => {
            super::absence::no_term_match(ranking.candidates).to_json()
        }
        _ => super::absence::diagnose(state, query, class_filter, false).to_json(),
    });
    // Never `across`: this path reads nodes out of memory, and a corpus sharing a vector
    // index has none here to read.
    body(reason, results, None, absent, false)
}

/// The local index's hits and the keyword arm's, fused by reciprocal rank and cut to `k`
/// (#1672).
///
/// **Why both.** An embedding ranks by what a passage is about, and ranks an exact token — a
/// statute number, a gauge id, `7Q10` — by what the model guesses it means. BM25 has the
/// opposite blind spot. Either alone loses the other's hits; fusing by rank keeps both without
/// a weight between them, which is what [`crate::retrieval::RRF_K`] explains.
///
/// `hits` is the vector arm uncut — every admitted row, one per node — and the keyword arm is
/// read uncut here, so neither ordering is truncated before the other can vote. A vector row
/// and a keyword node are one candidate when the row resolves to that node, which is the
/// resolution `vector_result` names its `id` by ([`hit_node`]) — so a dependency's row and
/// the same dependency's keyword node meet under `pkg::class/name`, and never under a local
/// node that happens to share the `class/name`. A row resolving to nothing keeps its path as
/// its key and can only be ranked by the vector arm.
///
/// Each row renders as its own arm renders it, with the fused score in `score`: a row the
/// index returned is the passage that scored, and a node only the keyword arm found — one
/// added since the index was built, say, or a dependency's while `merge_imported_index` is
/// off — is the keyword row. Both carry `origin`.
///
/// Ungated for the reason `vector_result` is: the light build is the one a pull request
/// compiles, and this is where the fused answer's shape is decided.
#[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
fn fused_results(
    state: &ServerState,
    query: &str,
    k: usize,
    class_filter: Option<&str>,
    bound: Option<(&super::bound::Bound, &str)>,
    hits: &[crate::retrieval::Hit],
) -> Vec<Value> {
    let ranking = keyword_ranking(state, query, class_filter, bound);

    let mut by_key_hit: std::collections::BTreeMap<String, &crate::retrieval::Hit> =
        std::collections::BTreeMap::new();
    let vector_order: Vec<String> = hits
        .iter()
        .map(|h| {
            let key = hit_node(state, h)
                .map(|n| n.qualified_id())
                .unwrap_or_else(|| h.path.clone());
            by_key_hit.entry(key.clone()).or_insert(h);
            key
        })
        .collect();
    let mut by_key_node: std::collections::BTreeMap<String, &super::Node> =
        std::collections::BTreeMap::new();
    let keyword_order: Vec<String> = ranking
        .scored
        .iter()
        .map(|(n, _)| {
            let key = n.qualified_id();
            by_key_node.entry(key.clone()).or_insert(*n);
            key
        })
        .collect();

    crate::retrieval::fuse(&[vector_order, keyword_order])
        .into_iter()
        .take(k)
        .filter_map(|(key, score)| match by_key_hit.get(&key) {
            Some(hit) => {
                let mut row = vector_result(state, hit);
                row["score"] = json!(score);
                Some(row)
            }
            None => by_key_node.get(&key).map(|n| keyword_row(n, score)),
        })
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
mod tests {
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

    // ── a row from another corpus ─────────────────────────────────────────────

    fn hit(path: &str, corpus: Option<&str>) -> crate::retrieval::Hit {
        crate::retrieval::Hit {
            path: path.to_string(),
            class: "concept".to_string(),
            label: "A".to_string(),
            passage: 0,
            text: "some text".to_string(),
            score: 0.5,
            truncated: false,
            corpus: corpus.map(str::to_string),
            properties: None,
            origin: None,
        }
    }

    /// A row out of another corpus's half of a shared index is named by the grammar.
    ///
    /// **This is the one branch #835 added to the rendered result, and it is asserted against
    /// a hand-built [`crate::retrieval::Hit`] rather than end to end.** Producing one for real
    /// needs a vector bucket, which no test here can reach; the renderer is a pure function of
    /// the row, so the row is what the test supplies.
    #[test]
    fn a_row_from_another_corpus_is_identified_and_not_resolved_locally() {
        let state = test_state();
        let foreign = vector_result(
            &state,
            &hit(".yidam/corpus/concept/levy.yml", Some("3f2a9c4d1b70")),
        );
        assert_eq!(foreign["corpus"], "3f2a9c4d1b70");
        assert_eq!(
            foreign["id"], "yidam://3f2a9c4d1b70/node/concept/levy",
            "a foreign row must be named in the grammar, not resolved through this repository"
        );
        // And the local resolver is not consulted for it: the fixture holds no such node, and
        // a renderer that had gone through `find_node` would have emitted null.
        assert!(find_node(&state, ".yidam/corpus/concept/levy.yml").is_none());
    }

    /// A local row is unchanged: `corpus` is null and the id is the one `get_node` takes.
    ///
    /// The pair is the assertion. A renderer that always went through the grammar would break
    /// #425's round trip, and one that never did would leave a foreign row anonymous — and
    /// each of those passes one of these two tests.
    #[test]
    fn a_local_row_keeps_the_id_get_node_resolves() {
        let state = test_state();
        let id = state.nodes.first().expect("a node").id.clone();
        let local = vector_result(&state, &hit(&format!(".yidam/corpus/{id}.yml"), None));
        assert_eq!(local["corpus"], Value::Null);
        assert_eq!(local["id"], id);
    }

    /// A foreign path the layout gives no kind is null rather than a guessed identifier.
    #[test]
    fn a_foreign_row_the_grammar_cannot_name_carries_no_id() {
        let state = test_state();
        let odd = vector_result(&state, &hit("some/other/layout.txt", Some("3f2a9c4d1b70")));
        assert_eq!(odd["id"], Value::Null);
        assert_eq!(odd["corpus"], "3f2a9c4d1b70");
    }

    /// A foreign catalog source renders as a `catalog` reference, not as a node.
    ///
    /// The shape RFC-0032 §2's P3 resolution found 55 of in two corpora, minted as nodes with
    /// relative segments inside them. It is also the row most likely to be truncated (§8.3),
    /// which is the other half of what a reader of a foreign row is entitled to know.
    #[test]
    fn a_foreign_catalog_source_is_a_catalog_reference() {
        let state = test_state();
        let mut row = hit(
            ".yidam/catalog/ohio-lobbying-register.md",
            Some("3f2a9c4d1b70"),
        );
        row.truncated = true;
        let rendered = vector_result(&state, &row);
        assert_eq!(
            rendered["id"],
            "yidam://3f2a9c4d1b70/catalog/ohio-lobbying-register"
        );
        assert_eq!(rendered["truncated"], true);
    }

    /// A hit from the middle of a long node says which passage it was (RFC-0060 §2.3).
    ///
    /// Its `text` is that passage and not the node's opening, so a caller quoting it needs the
    /// ordinal to know it is reading from the middle. The id stays the node's: `get_node` reads
    /// the whole of it.
    #[test]
    fn a_vector_hit_names_the_passage_that_scored() {
        let state = test_state();
        let mut row = hit("nodes/concept/a.md", None);
        row.passage = 3;
        let rendered = vector_result(&state, &row);
        assert_eq!(rendered["passage"], 3);
        assert_eq!(rendered["path"], "nodes/concept/a.md");
    }

    /// `&mut`, because `call` is: RFC-0029's write tier reloads the snapshot behind one
    /// dispatch arm. Every call in this module is a read tool and none of them reaches it.
    fn call_ok(state: &mut ServerState, name: &str, args: Value) -> Value {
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

    // ── the keyword arm's ranking ──────────────────────────────────────────────

    /// **The order the degraded arm returns, end to end.**
    ///
    /// This is the retrieval every released binary performs: `--features vector-read` is not
    /// in the release matrix, so `retrieve` degrades here and this is the only ranking a
    /// consumer's installed `yidam` can produce. Before #1026 it could not rank at all —
    /// every node holding all of the query's terms scored exactly `1.0`, the tie broke on the
    /// qualified id below, and the answer was the first `k` **alphabetically**.
    ///
    /// The fixture is built so the two orders disagree. `concept/a-long-review` and
    /// `concept/z-short-note` both contain `hydropeaking` and `dam`, so term presence scored
    /// both `1.0` and returned the long one first. `concept/c-low-flow` holds neither and is
    /// here because document frequency and mean length are properties of the *set*: without
    /// it, `dam` would be as rare as `hydropeaking` and every node would look short.
    ///
    /// The whole returned order is asserted, and that is the only assertion that distinguishes
    /// the two scorers. Membership is unchanged by design — `Bm25`'s IDF is the `+1` variant
    /// precisely so nothing drops out — and a score cannot be asserted either, because the
    /// defect being fixed was that the scores were equal.
    #[test]
    fn the_degraded_arm_ranks_by_bm25_and_not_alphabetically() {
        let mut state = test_state();
        // The fixture's own nodes and dependencies would both join the scanned set and move
        // the statistics. They are replaced rather than added to, so what this asserts is the
        // ordering of four documents a reader of this test can see.
        state.nodes = vec![
            node(
                "concept/a-long-review",
                "A review of sub-daily variation",
                "A review of the literature on sub-daily discharge variation below \
                 hydroelectric facilities, a phenomenon named hydropeaking, covering the \
                 regulatory history, the measurement record, the statistical summaries in \
                 common use, the ecological response studies, the mitigation trials, and the \
                 open questions that remain after forty years of work on rivers where a dam \
                 is present.",
            ),
            node(
                "concept/b-dam-history",
                "Reservoir history",
                "The dam was built in 1957 and raised in 1974, and the reservoir behind it \
                 stores two seasons of runoff.",
            ),
            node(
                "concept/c-low-flow",
                "Low flow",
                "Seven-day low flow with a ten-year recurrence interval, computed from the \
                 gauge record.",
            ),
            node(
                "concept/z-short-note",
                "Hydropeaking",
                "Hydropeaking at the dam: hydropeaking is the diel cycle.",
            ),
        ];
        state.dep_nodes = vec![];

        let result = call_ok(
            &mut state,
            "retrieve",
            json!({"query": "hydropeaking dam", "k": 4}),
        );
        let ids: Vec<&str> = result["results"]
            .as_array()
            .expect("results is an array")
            .iter()
            .map(|row| row["id"].as_str().expect("every row carries an id"))
            .collect();
        assert_eq!(
            ids,
            vec![
                "concept/z-short-note",
                "concept/a-long-review",
                "concept/b-dam-history",
            ],
            "alphabetical order would put `a-long-review` first: {result:#}"
        );
    }

    /// Four nodes, one of them the only one naming an exact token, `7Q10`.
    fn exact_token_nodes() -> Vec<super::super::Node> {
        vec![
            node(
                "concept/a-drought",
                "Drought",
                "Drought on regulated rivers and how low water is managed.",
            ),
            node(
                "concept/b-baseflow",
                "Baseflow",
                "The groundwater share of a river's flow in dry weather.",
            ),
            node(
                "concept/c-design-flow",
                "Design flow",
                "The 7Q10 statistic: lowest seven-day mean flow expected once a decade.",
            ),
            node(
                "concept/d-reservoir",
                "Reservoir release",
                "Releases from storage that keep a river above its permitted minimum.",
            ),
        ]
    }

    /// A vector hit for a fixture node, at the path a local index records it under.
    fn node_hit(id: &str, score: f32) -> crate::retrieval::Hit {
        crate::retrieval::Hit {
            score,
            ..hit(&format!(".yidam/corpus/{id}.yml"), None)
        }
    }

    /// The case #1672 was filed for: an exact token the embedding ranks last is ranked first.
    ///
    /// The vector arm is hand-built — no test here can embed a query — and puts the only node
    /// that says `7Q10` at the bottom, which is what a model does with a token it has no
    /// meaning for. The keyword arm finds it alone. Fused, it leads, and the cut at `k` keeps
    /// the vector arm's best beside it rather than dropping either arm's.
    #[test]
    fn an_exact_token_the_vector_arm_ranks_last_is_first_after_fusion() {
        let mut state = test_state();
        state.nodes = exact_token_nodes();
        state.dep_nodes = vec![];
        let hits = vec![
            node_hit("concept/a-drought", 0.9),
            node_hit("concept/b-baseflow", 0.8),
            node_hit("concept/d-reservoir", 0.7),
            node_hit("concept/c-design-flow", 0.1),
        ];

        let rows = fused_results(&state, "7Q10?", 2, None, None, &hits);
        let ids: Vec<&str> = rows.iter().map(|r| r["id"].as_str().unwrap()).collect();
        assert_eq!(
            ids,
            vec!["concept/c-design-flow", "concept/a-drought"],
            "the vector order alone would cut `c-design-flow` at k=2: {rows:#?}"
        );
        // The row the index returned renders as the index's row, at the fused score.
        let expected =
            1.0 / (crate::retrieval::RRF_K + 4.0) + 1.0 / (crate::retrieval::RRF_K + 1.0);
        let score = rows[0]["score"].as_f64().unwrap() as f32;
        assert!((score - expected).abs() < 1e-6, "{rows:#?}");
        assert_eq!(rows[0]["text"], "some text", "{rows:#?}");
        // Null and not absent: the key both arms carry, saying this node is the corpus's own.
        assert_eq!(rows[0]["origin"], Value::Null, "{rows:#?}");
    }

    /// A node only the keyword arm can see — an installed dependency's, in an index built
    /// without its rows — joins the fused answer as the keyword row, saying whose it is.
    #[test]
    fn a_keyword_only_node_joins_the_fused_answer_as_its_own_row() {
        let mut state = test_state();
        state.nodes = exact_token_nodes();
        state.nodes.retain(|n| n.id != "concept/c-design-flow");
        let mut dep = node(
            "concept/c-design-flow",
            "Design flow",
            "The 7Q10 statistic: lowest seven-day mean flow expected once a decade.",
        );
        dep.origin = Some("hydrology".to_string());
        state.dep_nodes = vec![dep];
        let hits = vec![
            node_hit("concept/a-drought", 0.9),
            node_hit("concept/b-baseflow", 0.8),
        ];

        let rows = fused_results(&state, "7q10", 3, None, None, &hits);
        assert_eq!(rows.len(), 3, "{rows:#?}");
        let dep = rows
            .iter()
            .find(|r| r["origin"] == "hydrology")
            .unwrap_or_else(|| panic!("the dependency's node is in the answer: {rows:#?}"));
        assert_eq!(
            dep["text"],
            "The 7Q10 statistic: lowest seven-day mean flow expected once a decade."
        );
        assert_eq!(dep["corpus"], Value::Null, "{rows:#?}");
    }

    /// A dependency's row, as a local index holds it: under `.yidam/tonpa/`, naming its
    /// package.
    fn dep_hit(pkg: &str, id: &str, score: f32) -> crate::retrieval::Hit {
        crate::retrieval::Hit {
            score,
            origin: Some(pkg.to_string()),
            ..hit(&format!(".yidam/tonpa/{pkg}/corpus/{id}.yml"), None)
        }
    }

    /// The row #2333 is about: a dependency's node, ranked by the index, comes back saying
    /// whose it is and under the id `get_node` returns it by.
    ///
    /// The fixture's dependency and the repository each hold a node of one `class/name`.
    /// That pair is the hazard. A renderer that resolved the dependency's row the way it
    /// resolves a local one would find this repository's node at the end of the path and
    /// name the wrong corpus's.
    #[test]
    fn a_dependency_row_is_named_by_its_package_and_never_by_a_local_namesake() {
        let mut state = test_state();
        let theirs = state.dep_nodes.first().expect("a dependency node");
        let pkg = theirs.origin.clone().expect("it names its package");
        let theirs = theirs.id.clone();
        assert!(
            state.nodes.iter().any(|n| n.id == theirs),
            "the fixture no longer holds a local node sharing the dependency's id"
        );

        let row = vector_result(&state, &dep_hit(&pkg, &theirs, 0.5));
        assert_eq!(row["origin"], pkg.as_str(), "{row:#?}");
        assert_eq!(row["id"], format!("{pkg}::{theirs}"), "{row:#?}");
        assert_eq!(row["corpus"], Value::Null, "installed, not a shared index");
        assert_eq!(
            row["path"],
            format!(".yidam/tonpa/{pkg}/corpus/{theirs}.yml"),
            "the path the keyword arm reports for the same node"
        );

        // And the id is a handle: `get_node` returns the dependency's node for it.
        let id = row["id"].as_str().unwrap().to_string();
        let fetched = call_ok(&mut state, "get_node", serde_json::json!({ "id": id }));
        assert_eq!(fetched["origin"], pkg.as_str(), "{fetched:#?}");

        // The local namesake is still its own row, under its own id.
        let local = vector_result(&state, &node_hit(&theirs, 0.5));
        assert_eq!(local["origin"], Value::Null);
        assert_eq!(local["id"], theirs.as_str());
    }

    /// A dependency since uninstalled, or one whose node is gone: the row keeps saying whose
    /// it was and carries no id, because there is no node to fetch.
    #[test]
    fn a_dependency_row_resolving_to_no_node_carries_no_id() {
        let state = test_state();
        let row = vector_result(&state, &dep_hit("never-installed", "concept/x", 0.5));
        assert_eq!(row["origin"], "never-installed");
        assert_eq!(row["id"], Value::Null, "{row:#?}");
    }

    /// Both arms found the dependency's node, and it is one row of the answer, not two.
    ///
    /// They meet under `pkg::class/name`. The local node of the same `class/name` is a
    /// different candidate and stays one — fusing the two would add a dependency's vector
    /// rank to this repository's node, and hand back the wrong corpus's text for it.
    #[test]
    fn a_dependency_row_fuses_with_its_own_keyword_row_and_not_a_namesakes() {
        let mut state = test_state();
        state.nodes = exact_token_nodes();
        let mut dep = node(
            "concept/c-design-flow",
            "Design flow (upstream)",
            "Upstream's account of the 7Q10 statistic and the decade it is expected over.",
        );
        dep.origin = Some("hydrology".to_string());
        state.dep_nodes = vec![dep];
        let hits = vec![
            node_hit("concept/a-drought", 0.9),
            dep_hit("hydrology", "concept/c-design-flow", 0.8),
            node_hit("concept/c-design-flow", 0.1),
        ];

        let rows = fused_results(&state, "7q10", 10, None, None, &hits);
        let named = |id: &str| -> Vec<&Value> { rows.iter().filter(|r| r["id"] == id).collect() };
        let theirs = named("hydrology::concept/c-design-flow");
        let ours = named("concept/c-design-flow");
        assert_eq!(
            theirs.len(),
            1,
            "the dependency's node is one row: {rows:#?}"
        );
        assert_eq!(ours.len(), 1, "and the namesake is another: {rows:#?}");
        assert_eq!(
            rows.len(),
            3,
            "three nodes were found, by either arm: {rows:#?}"
        );
        assert_eq!(theirs[0]["origin"], "hydrology");
        assert_eq!(ours[0]["origin"], Value::Null);

        // Both arms voted for each, and each vote went to the right one: the dependency's
        // row is second in the vector arm and the namesake third, and the sum says so.
        let rrf = |rank: f32| 1.0 / (crate::retrieval::RRF_K + rank);
        let score = |row: &Value| row["score"].as_f64().unwrap() as f32;
        assert!(score(theirs[0]) > rrf(1.0), "one arm alone: {rows:#?}");
        assert!(score(ours[0]) > rrf(1.0), "one arm alone: {rows:#?}");
        let keyword = score(ours[0]) - rrf(3.0);
        let theirs_keyword = score(theirs[0]) - rrf(2.0);
        assert!(
            (keyword + theirs_keyword - rrf(1.0) - rrf(2.0)).abs() < 1e-6,
            "the keyword arm ranked the two first and second, in some order: {rows:#?}"
        );
        // Rendered as the index's row — the passage that scored — not as the keyword row.
        assert_eq!(theirs[0]["text"], "some text", "{rows:#?}");
    }

    /// Without an index, and with one whose model could not load, the answer is the keyword
    /// arm's alone — the same rows in the same order, at BM25 scores. Fusion is for the case
    /// where both arms answered, and neither of these is it.
    #[test]
    fn the_no_index_and_model_unavailable_answers_are_unfused() {
        let mut state = test_state();
        state.nodes = exact_token_nodes();
        state.dep_nodes = vec![];

        let no_index = call_ok(
            &mut state,
            "retrieve",
            json!({"query": "river flow", "k": 4}),
        );
        let mut unavailable = keyword_retrieve(
            &state,
            "river flow",
            4,
            None,
            None,
            Some(crate::retrieval::MODEL_UNAVAILABLE),
        );
        with_matched_aliases(&state, "river flow", &mut unavailable);
        with_snippets("river flow", false, &mut unavailable);
        assert_eq!(no_index["results"], unavailable["results"]);
        assert_eq!(unavailable["degraded_reason"], "model_unavailable");

        let ranking = keyword_ranking(&state, "river flow", None, None);
        let bm25: Vec<f32> = ranking.scored.iter().map(|(_, s)| *s).collect();
        let scores: Vec<f32> = no_index["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["score"].as_f64().unwrap() as f32)
            .collect();
        assert_eq!(scores, bm25, "a degraded score is BM25's, not a fused one");
    }

    /// A node with a `label`, a `description` and a body, in the shape the keyword arm scans.
    ///
    /// `content` carries the description again because that is what a corpus file holds — the
    /// haystack is `label + description + content` and a fixture whose body did not repeat its
    /// own prose would score unlike any real node.
    fn node(id: &str, label: &str, description: &str) -> super::super::Node {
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

    #[test]
    fn an_unknown_class_filter_is_rejected_before_the_search() {
        let mut state = test_state();
        let result = call_ok(
            &mut state,
            "retrieve",
            json!({"query": "graph", "class": "concpt"}),
        );

        assert_eq!(result["rejected"]["code"], "unknown-class");
        assert!(
            result["rejected"]["message"]
                .as_str()
                .unwrap()
                .contains("did you mean `concept`"),
            "the near miss is the whole value of the rejection: {}",
            result["rejected"]["message"]
        );
        assert!(result["results"].as_array().unwrap().is_empty());
        assert!(
            result["absence"].is_null(),
            "a rejection is not an absence; carrying both answers two questions with one key"
        );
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

    /// A declared class nobody has written into is a statement about the corpus.
    #[test]
    fn a_declared_class_with_no_instances_says_so() {
        let mut state = test_state();
        let result = call_ok(
            &mut state,
            "retrieve",
            json!({"query": "graph", "class": "silent"}),
        );

        assert!(result["rejected"].is_null());
        assert_eq!(result["absence"]["code"], "class-unpopulated");
        assert_eq!(result["absence"]["instances"], 0);
    }

    /// Without an ontology, neither class answer is derivable — and saying so is the answer.
    ///
    /// `retrieve` is `core`, so unlike `query`'s family it cannot hide behind the `ontology`
    /// tier. Reporting `class-unpopulated` here would assert a declaration this corpus has not
    /// made; rejecting would assert the name is wrong on the same missing evidence. The honest
    /// third answer is that this tool cannot tell, which is still worth more to a caller than
    /// the silence it used to get.
    #[test]
    fn an_unschematised_corpus_says_it_cannot_tell_a_typo_from_an_empty_class() {
        let mut state = test_state();
        state.classes.clear();
        let result = call_ok(
            &mut state,
            "retrieve",
            json!({"query": "graph", "class": "gauge"}),
        );

        assert!(
            result["rejected"].is_null(),
            "nothing declares a class here, so nothing can call this name wrong"
        );
        assert_eq!(result["absence"]["code"], "class-undeclared");
    }

    /// Keyword search that read everything and matched nothing says which of the two it is.
    ///
    /// `instances` is the load-bearing half. *None of four* is a statement about the query's
    /// words; *none of zero* would be a statement about the corpus, and the codes must not be
    /// readable as each other.
    #[test]
    fn words_the_corpus_does_not_use_are_not_reported_as_missing_coverage() {
        let mut state = test_state();
        let result = call_ok(
            &mut state,
            "retrieve",
            json!({"query": "hydropeaking ramping"}),
        );

        assert!(result["rejected"].is_null());
        assert_eq!(result["absence"]["code"], "no-term-match");
        assert_eq!(
            result["absence"]["instances"], 4,
            "two local nodes and two from the dependency were all read"
        );
    }

    #[test]
    fn a_query_with_no_searchable_terms_says_so() {
        let mut state = test_state();
        let result = call_ok(&mut state, "retrieve", json!({"query": "   "}));

        assert_eq!(result["absence"]["code"], "query-no-terms");
    }

    /// Null exactly when the answer is non-empty — the half a server gets wrong by being
    /// helpful. A code meaning `fine` makes the one field a caller consults about silence
    /// ambiguous, which is the failure it was added to end.
    #[test]
    fn an_answer_that_found_something_carries_neither_key() {
        let mut state = test_state();
        let result = call_ok(&mut state, "retrieve", json!({"query": "knowledge graph"}));

        assert!(!result["results"].as_array().unwrap().is_empty());
        assert!(result["rejected"].is_null());
        assert!(result["absence"].is_null());
    }

    /// The other end of #853: a cut row must render differently from a whole one.
    ///
    /// Held against `vector_result` directly rather than through a `retrieve` call, because a
    /// truncated row can only come from a remote index and no test in this repository can
    /// stand one up. The transport half of the round trip — that the flag the push writes is
    /// the flag the decoder reads — is `s3vectors::ops`'s
    /// `a_row_the_push_had_to_cut_comes_back_saying_so`.
    ///
    /// **Ungated since #835**, with [`vector_result`] itself: it is a function of a `Hit`, so
    /// gating the test put it in the build no pull request compiles — which is where this one
    /// was found broken by an unrelated field being added to the struct.
    #[test]
    fn a_cut_row_renders_differently_from_a_whole_one() {
        let state = test_state();
        let row = |truncated: bool| crate::retrieval::Hit {
            path: ".yidam/catalog/a-long-source.md".to_string(),
            class: "source".to_string(),
            label: "A long source".to_string(),
            passage: 0,
            text: "half of it".to_string(),
            score: 0.5,
            truncated,
            corpus: None,
            properties: None,
            origin: None,
        };

        let whole = vector_result(&state, &row(false));
        let cut = vector_result(&state, &row(true));

        assert_ne!(whole, cut, "a cut row rendered exactly like a whole one");
        assert_eq!(cut["truncated"], true);
        // Present and false, not absent: a client testing the key must not have to tell
        // "whole" apart from "a server too old to say".
        assert_eq!(whole["truncated"], false);
    }

    /// The keyword path answers the same key, and answers `false` about every row.
    ///
    /// Not a formality: `truncated` is required on every result, and the light build renders
    /// only this arm — so a key added on the vector path alone would be a contract a light
    /// server silently failed.
    #[test]
    fn the_keyword_path_says_its_text_is_whole() {
        let mut state = test_state();
        let result = call_ok(&mut state, "retrieve", json!({"query": "knowledge graph"}));
        let results = result["results"].as_array().unwrap();
        assert!(!results.is_empty());
        for r in results {
            assert_eq!(r["truncated"], false, "{r:#?}");
            assert_eq!(r["passage"], 0, "{r:#?}");
        }
    }

    #[test]
    fn retrieve_without_index_degrades_to_keyword() {
        let mut state = test_state();
        let result = call_ok(&mut state, "retrieve", json!({"query": "knowledge graph"}));
        assert_eq!(result["degraded"], true);
        let results = result["results"].as_array().unwrap();
        assert!(!results.is_empty());
        assert_eq!(results[0]["class"], "concept");
        assert_eq!(results[0]["label"], "Knowledge graph");
    }

    #[test]
    fn retrieve_honors_class_filter_and_k() {
        let mut state = test_state();
        let result = call_ok(
            &mut state,
            "retrieve",
            json!({"query": "graph", "class": "nonexistent", "k": 1}),
        );
        assert!(result["results"].as_array().unwrap().is_empty());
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

    /// A dependency's nodes are searchable, and every result says whose it is.
    ///
    /// Withholding them would be the wrong answer to "what is known about X": an agent
    /// asking that should be told when the answer lives in a corpus this repository merely
    /// installed. Labelling them is what keeps that from reading as this repository's claim.
    #[test]
    fn retrieve_spans_dependencies_and_labels_their_origin() {
        let mut state = super::super::tests::test_state();
        let out = call_ok(
            &mut state,
            "retrieve",
            json!({"query": "knowledge graph", "k": 10}),
        );
        let results = out["results"].as_array().expect("results");

        let foreign: Vec<&Value> = results
            .iter()
            .filter(|r| r["origin"].as_str() == Some("upstream"))
            .collect();
        assert_eq!(
            foreign.len(),
            1,
            "the dependency's node must be findable: {results:#?}"
        );
        assert_eq!(foreign[0]["id"], "upstream::concept/knowledge-graph");
        assert_eq!(
            foreign[0]["path"], ".yidam/tonpa/upstream/corpus/concept/knowledge-graph.yml",
            "a foreign node's path must point into the dependency, not into this corpus"
        );

        // `origin` is null for local nodes rather than absent, so a consumer testing the key
        // never has to distinguish "local" from "a server too old to say".
        let local: Vec<&Value> = results.iter().filter(|r| r["origin"].is_null()).collect();
        assert!(
            !local.is_empty(),
            "local nodes must still be returned: {results:#?}"
        );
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

    /// #2441: a long passage is cut to a window around the first query word, marked at each
    /// cut end, and a short one is returned whole and says so.
    #[test]
    fn a_snippet_opens_before_the_match_and_marks_its_cuts() {
        let filler = "lorem ipsum dolor sit amet ".repeat(30);
        let text = format!("{filler}the stampede begins when entries expire together. {filler}");
        let cut = snippet(&text, "why a stampede").unwrap();
        assert!(cut.starts_with('…') && cut.ends_with('…'), "{cut}");
        assert!(cut.contains("stampede begins"), "{cut}");
        let body = cut.trim_matches('…');
        assert!(
            body.chars().count() <= SNIPPET_CHARS,
            "{}",
            body.chars().count()
        );
        assert!(
            !body.starts_with(' ') && text.contains(body),
            "cut at word boundaries: {cut}"
        );

        let opening = snippet(&text, "nothing here matches").unwrap();
        assert!(
            !opening.starts_with('…') && opening.ends_with('…'),
            "{opening}"
        );
        assert!(opening.starts_with("lorem ipsum"), "{opening}");
        assert_eq!(snippet("A short passage.", "short"), None);
    }

    /// #2441: `retrieve` answers snippets by default, the passage when asked, and never cuts
    /// a row `get_node` could not open.
    #[test]
    fn retrieve_answers_snippets_unless_the_passage_is_asked_for() {
        let mut state = test_state();
        let long = format!(
            "A graph of knowledge. {}",
            "nodes and typed edges ".repeat(40)
        );
        state.nodes[0].description = long.clone();
        let row = |v: &Value| {
            v["results"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["id"] == "concept/knowledge-graph")
                .cloned()
                .unwrap()
        };
        let default = call_ok(&mut state, "retrieve", json!({"query": "knowledge graph"}));
        let cut = row(&default);
        assert_eq!(cut["snippet"], true, "{cut}");
        assert!(cut["text"].as_str().unwrap().chars().count() < long.chars().count());
        for r in default["results"].as_array().unwrap() {
            assert!(r["snippet"].is_boolean(), "on every row: {r}");
        }

        let asked = call_ok(
            &mut state,
            "retrieve",
            json!({"query": "knowledge graph", "text": "passage"}),
        );
        assert_eq!(row(&asked)["snippet"], false);
        assert_eq!(row(&asked)["text"], long.as_str());

        let mut foreign = json!({"results": [{"corpus": "elsewhere", "text": long}]});
        with_snippets("knowledge graph", false, &mut foreign);
        assert_eq!(
            foreign["results"][0]["snippet"], false,
            "a foreign row keeps its text"
        );
        assert_eq!(foreign["results"][0]["text"], long.as_str());
    }

    fn aliased_state() -> ServerState {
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
    fn a_class_alias_filters_retrieve_and_says_so() {
        let mut state = aliased_state();
        let by_alias = call_ok(
            &mut state,
            "retrieve",
            json!({"query": "graph", "class": "  notion "}),
        );
        assert!(by_alias["rejected"].is_null(), "{by_alias}");
        assert_eq!(by_alias["class_resolved_from"], "  notion ");
        let rows = by_alias["results"].as_array().unwrap();
        assert!(!rows.is_empty());
        assert!(rows.iter().all(|r| r["class"] == "concept"), "{by_alias}");

        let by_name = call_ok(
            &mut state,
            "retrieve",
            json!({"query": "graph", "class": "concept"}),
        );
        assert!(by_name["class_resolved_from"].is_null(), "{by_name}");
        let unfiltered = call_ok(&mut state, "retrieve", json!({"query": "graph"}));
        assert!(unfiltered["class_resolved_from"].is_null(), "{unfiltered}");
    }

    #[test]
    fn an_alias_two_classes_share_is_rejected_by_retrieve() {
        let mut state = aliased_state();
        let result = call_ok(
            &mut state,
            "retrieve",
            json!({"query": "graph", "class": "idea"}),
        );
        assert_eq!(result["rejected"]["code"], "unknown-class");
        let message = result["rejected"]["message"].as_str().unwrap();
        assert!(
            message.contains("`concept`") && message.contains("`silent`"),
            "{message}"
        );
        assert!(result["results"].as_array().unwrap().is_empty());
        assert!(result["class_resolved_from"].is_null());
    }

    #[test]
    fn a_hit_named_by_the_whole_query_carries_the_alias() {
        let mut state = aliased_state();
        let result = call_ok(&mut state, "retrieve", json!({"query": "kg"}));
        let rows = result["results"].as_array().unwrap();
        let hit = rows
            .iter()
            .find(|r| r["id"] == "concept/knowledge-graph")
            .expect("the alias is in the node's text, so keyword search finds it");
        assert_eq!(hit["matched_alias"], json!({"name": "KG"}));

        let former = call_ok(
            &mut state,
            "retrieve",
            json!({"query": "Semantic  Network"}),
        );
        let hit = &former["results"].as_array().unwrap()[0];
        assert_eq!(
            hit["matched_alias"],
            json!({"name": "semantic network", "kind": "former"})
        );
    }

    #[test]
    fn a_hit_matched_by_its_label_or_a_part_carries_no_alias() {
        let mut state = aliased_state();
        for query in ["knowledge graph", "graph", "kg graph"] {
            let result = call_ok(&mut state, "retrieve", json!({ "query": query }));
            let rows = result["results"].as_array().unwrap();
            assert!(!rows.is_empty(), "{query}");
            for r in rows {
                assert!(
                    r.as_object().unwrap().contains_key("matched_alias"),
                    "present and null, not absent: {r}"
                );
                assert!(r["matched_alias"].is_null(), "{query}: {r}");
            }
        }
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
