//! What an id names: the node it resolves to, the refusal when it names none, and the other
//! names a node goes by.
//!
//! Every tool that takes an id or answers with a node reads these, so they sit in no one tool's
//! module.

use serde_json::Value;

use super::refusal::{Code, Refusal};
use super::ServerState;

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
pub(super) const CANONICAL_IDS: &str = "the id `retrieve` and `list_nodes` return";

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
pub(super) fn aliases_under(
    n: &super::Node,
    class: Option<&crate::corpus::Class>,
) -> Vec<crate::corpus::KeptAlias> {
    crate::corpus::Node::parse(std::path::PathBuf::new(), n.id.clone(), n.content.clone())
        .kept_aliases(class)
}

/// Each alias as a read serves it: `{"name", "kind"?}`.
pub(super) fn aliases_json(aliases: &[crate::corpus::KeptAlias]) -> Vec<Value> {
    aliases
        .iter()
        .map(crate::corpus::KeptAlias::to_json)
        .collect()
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::super::tests::test_state;
    use super::super::tools::tests::{call_ok, refusal};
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
}
