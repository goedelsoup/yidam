//! The graph reads: `query`, `paths`, `estimate`, `pack`, `get_node`, `neighbors` and `list_nodes`.

use serde_json::{json, Value};

use super::refusal::{Code, Refusal};
use super::resolve::{
    aliases_json, aliases_under, find_any_node, find_node, node_aliases, unknown_node,
    CANONICAL_IDS,
};
use super::tools::internal;
use super::ServerState;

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
pub(super) fn query(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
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
pub(super) fn paths(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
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
pub(super) fn estimate(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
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
pub(super) fn pack(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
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

pub(super) fn neighbors(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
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
pub(super) fn list_nodes(state: &ServerState, args: &Value) -> Value {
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
pub(super) fn class_argument(
    state: &ServerState,
    args: &Value,
) -> (Option<String>, Option<String>) {
    let Some(arg) = args["class"].as_str() else {
        return (None, None);
    };
    match super::absence::resolve_class(state, arg) {
        super::absence::ClassArg::Class(c) => (Some(c.name), c.from),
        _ => (Some(arg.to_string()), None),
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::test_state;
    use super::super::tools::call;
    use super::super::tools::tests::{aliased_state, call_ok};
    use super::*;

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
}
