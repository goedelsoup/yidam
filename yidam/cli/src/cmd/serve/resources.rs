//! MCP resources — the corpus, skills, and decisions exposed as `yidam://` URIs.
//!
//! # One reading of `yidam://`
//!
//! This surface used to answer *what does this URI name?* with its own chain of
//! `strip_prefix` calls, and [`yidam_core::uri`] answers the same question for every other
//! caller in the repository. Two readers of one scheme is the defect RFC-0032 §1 is about,
//! reproduced inside the fix — so [`parse_resource`] reads the grammar's parse and adds only
//! what the grammar deliberately cannot name.
//!
//! **Two of RFC-0005's five frozen URIs are not references (#779).**
//! `yidam://corpus/<class>` names a *set* of things and `yidam://graph/summary` a *computed
//! view*; the grammar addresses things with identity, and forcing either into a kind would make
//! `reference_conforms` false for a URI the contract declares valid. So they are named here,
//! where they are served, as [`Resource::Collection`] and [`Resource::Report`] — one parser, two
//! stated exceptions, rather than a second vocabulary that happens to overlap.
//!
//! # What this surface does not gain
//!
//! **A corpus slot.** The addressing plan had this step add one, so a client could fetch a node
//! from a named dependency. Measured before building it: `ReadMcpResourceTool` was invoked 0
//! times across 1,638 local sessions, for any server, and 0 of the 16 derived corpora write
//! `cites:` or vendor a dependency. It would have been a slot for an address nobody writes,
//! reachable by a mechanism nobody calls, and it spends a contract minor bump to ship. So a
//! parsed reference naming *any* corpus is refused here, in one arm that says so — the decision
//! is in the code rather than in its absence.
//!
//! # Reads through the grammar, writes the frozen spelling
//!
//! [`list`] keeps emitting `yidam://corpus/<class>/<name>`, which is not what
//! `render_reference` would emit for the same node. RFC-0005 froze the spelling and this step
//! spends no contract bump, so the freeze wins; what is unified is the *reading*. A test asserts
//! the two halves agree — every URI `list` emits, `read` resolves.

use serde_json::{json, Value};
use std::collections::BTreeMap;

use yidam_core::uri::{parse_reference, Kind, Reference};

use super::{RpcError, ServerState};

/// What a `yidam://` URI names, in the one reading this repository has.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Resource {
    /// A thing with identity — a node, a skill, a decision — as the grammar reads it.
    Thing(Reference),
    /// Every instance of a class. A set of things, and so not a reference (#779).
    Collection(String),
    /// A computed view. Not a reference either (#779).
    Report(String),
}

/// Which of the three a URI names, or `None` when this surface does not serve it.
///
/// **Arity and kind decide, not [`yidam_core::uri::reference_conforms`].** Conformance answers
/// *may this be written into a URI*, which is a different question from *does this corpus
/// contain it*: two of the sixteen measured corpora name classes `NonConformance` and
/// `DischargePoint` (#777), and gating on conformance here would stop serving their nodes. The
/// grammar's job is to parse the string; the corpus decides what exists.
fn parse_resource(uri: &str) -> Option<Resource> {
    if !uri.starts_with("yidam://") {
        return None;
    }
    let r = parse_reference(uri)?;
    // A pin and a property path are both meaningful in a reference and neither is servable here:
    // this surface answers for the working corpus at HEAD and holds no revision machinery.
    if r.rev.is_some() || r.fragment.is_some() {
        return None;
    }
    match r.corpus.as_deref() {
        // RFC-0005 spends the authority slot on `graph` for its one report, which costs a corpus
        // actually named `graph` its address on this surface — a cost the freeze already imposed
        // and this only makes visible.
        Some("graph") => Some(Resource::Report(r.path)),
        // The corpus slot this step deliberately did not add.
        //
        // This arm also swallows `yidam://catalog/x` and `yidam://issue/1`, which
        // `split_authority` reads as corpora named `catalog` and `issue` because it unfreezes
        // only three authority words. Neither is in RFC-0005's five, so refusing them is the
        // right outcome by the wrong route; the day one becomes a resource, the authority slot
        // is where to look.
        Some(_) => None,
        // Which shapes are served is `SHAPES`' to say, and nothing here says it again: a shape
        // read here and missing from `resources/templates/list` would need a second list.
        None => {
            let shape = Shape::serving(r.kind, r.segments().len())?;
            Some(if shape.names_a_set() {
                Resource::Collection(r.path)
            } else {
                Resource::Thing(r)
            })
        }
    }
}

/// One parameterised URI shape this surface serves.
///
/// **One table, three readers (#1677).** [`parse_resource`] accepts a URI only when a row here
/// has its kind and its number of path segments, [`list`] spells each URI from a row's `head`,
/// and [`templates`] describes every row. `resources/templates/list` answered `[]` until then,
/// while `resources/read` took four shapes with a variable in them; a table written beside the
/// reader would have been a second statement of which four.
///
/// `yidam://graph/summary` is not a row. It has no variable, so it is a resource and not a
/// template, and [`list`] names it outright.
struct Shape {
    /// The kind the grammar reads this shape's URIs as.
    kind: Kind,
    /// RFC-0005's frozen spelling of everything before the path.
    head: &'static str,
    /// One variable per path segment, under the names RFC-0005 writes them with. How many
    /// there are is the arity [`parse_resource`] accepts.
    vars: &'static [&'static str],
    name: &'static str,
    description: &'static str,
}

const CLASS: Shape = Shape {
    kind: Kind::Node,
    head: "yidam://corpus/",
    vars: &["class"],
    name: "class",
    description: "Every instance of one class, one line each: label, id and description.",
};
const NODE: Shape = Shape {
    kind: Kind::Node,
    head: "yidam://corpus/",
    vars: &["class", "name"],
    name: "node",
    description: "One node, as the source of its file. Its id is `<class>/<name>`.",
};
const SKILL: Shape = Shape {
    kind: Kind::Skill,
    head: "yidam://skills/",
    vars: &["name"],
    name: "skill",
    description: "One skill, as the text of its file. `name` is the file name without its \
                  extension.",
};
const DECISION: Shape = Shape {
    kind: Kind::Decision,
    head: "yidam://decisions/",
    vars: &["name"],
    name: "decision",
    description: "One decision record, as the text of its file. `name` is the file name \
                  without its extension.",
};

/// Every shape there is. A `Shape` left out of it is one [`parse_resource`] refuses.
const SHAPES: [&Shape; 4] = [&CLASS, &NODE, &SKILL, &DECISION];

impl Shape {
    /// The row a parsed reference of this kind and this many path segments is served by.
    fn serving(kind: Kind, arity: usize) -> Option<&'static Self> {
        SHAPES
            .into_iter()
            .find(|s| s.kind == kind && s.vars.len() == arity)
    }

    /// A path shorter than its kind's names no one thing, so it names every thing under it:
    /// `yidam://corpus/<class>` is a node path without its name (#779).
    fn names_a_set(&self) -> bool {
        self.vars.len() < self.kind.path_arity()
    }

    /// The URI of one resource of this shape. `path` is what the reader hands back as the
    /// reference's path: a class, a node id, or a name.
    fn uri(&self, path: &str) -> String {
        format!("{}{path}", self.head)
    }

    /// The shape as an RFC 6570 URI template, one `{variable}` to a path segment.
    ///
    /// **A value is compared as written.** RFC 6570 has a client percent-encode whatever a
    /// `{variable}` holds outside `A-Z a-z 0-9 - . _ ~`, and this reader decodes nothing. A
    /// slug holds none of those, so every conforming name expands to a URI that is read. A
    /// name holding one is listed raw by [`list`], as it was before there were templates, and
    /// is reached from there.
    fn uri_template(&self) -> String {
        let vars: Vec<String> = self.vars.iter().map(|v| format!("{{{v}}}")).collect();
        format!("{}{}", self.head, vars.join("/"))
    }
}

/// The URI a skill is read at, which is what a prompt reads to answer (#1677).
pub(crate) fn skill_uri(name: &str) -> String {
    SKILL.uri(name)
}

/// What every resource on this surface is served as, node source included.
const TEXT: &str = "text/plain";

fn text_contents(uri: &str, text: String) -> Value {
    json!({"contents": [{"uri": uri, "mimeType": TEXT, "text": text}]})
}

/// `resources/templates/list`: every row of [`SHAPES`] as an MCP resource template.
///
/// It reads no state. Which shapes exist is a fact about this server; which values fill them
/// is a fact about the corpus, and `resources/list` is where that is answered.
pub(crate) fn templates() -> Value {
    let templates: Vec<Value> = SHAPES
        .into_iter()
        .map(|shape| {
            json!({
                "uriTemplate": shape.uri_template(),
                "name": shape.name,
                "description": shape.description,
                "mimeType": TEXT,
            })
        })
        .collect();
    json!({"resourceTemplates": templates})
}

/// True when the node counts as an open question, by any of the three arms the frozen
/// contract names: a `?`-prefixed label, an `[open]` claim in the body, or an open tag in a
/// property the class declared `type: claim`. Shared with the `open_questions` tool.
///
/// One predicate, shared with the reports.
///
/// This was a second copy of `label.starts_with('?') || content.contains("[open]")`, so a
/// corpus whose tags are structured was under-reported by the MCP server and by
/// `open-questions` in exactly the same way — which is the kind of agreement that looks like
/// correctness.
pub(crate) fn has_open_claim(state: &ServerState, node: &super::Node) -> bool {
    crate::claims::has_open_claim(
        &node.label,
        &node.content,
        state.claim_fields.for_class(&node.class),
    )
}

fn classes(state: &ServerState) -> BTreeMap<String, usize> {
    let mut map = BTreeMap::new();
    for node in &state.nodes {
        *map.entry(node.class.clone()).or_insert(0) += 1;
    }
    map
}

pub(crate) fn list(state: &ServerState) -> Value {
    let mut resources = vec![json!({
        "uri": "yidam://graph/summary",
        "name": "graph summary",
        "description": "Class list, node count, and open-question count",
        "mimeType": TEXT
    })];

    for (class, count) in classes(state) {
        resources.push(json!({
            "uri": CLASS.uri(&class),
            "name": class,
            "description": format!("All {count} instance(s) of class {class:?}"),
            "mimeType": TEXT
        }));
    }
    for node in &state.nodes {
        resources.push(json!({
            "uri": NODE.uri(&node.id),
            "name": node.label,
            "description": node.description,
            "mimeType": TEXT
        }));
    }
    for (name, _) in state.served_skills() {
        resources.push(json!({
            "uri": SKILL.uri(name),
            "name": name,
            "mimeType": TEXT
        }));
    }
    for (name, _) in &state.decisions {
        resources.push(json!({
            "uri": DECISION.uri(name),
            "name": name,
            "mimeType": TEXT
        }));
    }

    json!({"resources": resources})
}

pub(crate) fn read(state: &ServerState, uri: &str) -> Result<Value, RpcError> {
    let not_found = || RpcError::invalid_params(format!("unknown resource: {uri}"));
    let text = match parse_resource(uri).ok_or_else(not_found)? {
        Resource::Report(name) if name == "summary" => graph_summary(state),
        Resource::Report(_) => return Err(not_found()),
        Resource::Collection(class) => {
            let mut lines: Vec<String> = state
                .nodes
                .iter()
                .filter(|n| n.class == class)
                .map(|n| format!("- {} ({}): {}", n.label, n.id, n.description))
                .collect();
            if lines.is_empty() {
                return Err(not_found());
            }
            lines.insert(0, format!("Instances of class {class:?}:"));
            lines.join("\n")
        }
        Resource::Thing(r) => match r.kind {
            Kind::Node => state
                .nodes
                .iter()
                .find(|n| n.id == r.path)
                .ok_or_else(not_found)?
                .content
                .clone(),
            Kind::Skill => state
                .served_skills()
                .into_iter()
                .find(|(n, _)| *n == r.path)
                .map(|(_, text)| text.to_string())
                .ok_or_else(not_found)?,
            Kind::Decision => named(&state.decisions, &r.path).ok_or_else(not_found)?,
            // `parse_resource` admits no other kind as a `Thing`; this arm exists so adding one
            // to the grammar is a compile error here rather than a resource that silently 404s.
            Kind::Crate | Kind::Catalog | Kind::Issue => return Err(not_found()),
        },
    };
    Ok(text_contents(uri, text))
}

fn named(pairs: &[(String, String)], name: &str) -> Option<String> {
    pairs
        .iter()
        .find(|(n, _)| n == name)
        .map(|(_, content)| content.clone())
}

fn graph_summary(state: &ServerState) -> String {
    let open = state
        .nodes
        .iter()
        .filter(|n| has_open_claim(state, n))
        .count();
    // The open **edges**, which `open_questions` now lists beside the node ones (#857). A
    // summary that stopped at the nodes would tell an agent a smaller number than the tool it
    // is a summary of. Rendered only when there are some: a corpus that tags no edge reads
    // exactly as it did.
    let open_edges: usize = state
        .nodes
        .iter()
        .map(|n| {
            crate::claims::edge_claims(&n.content)
                .iter()
                .filter(|c| c.standing == "open")
                .count()
        })
        .sum();
    let open = match open_edges {
        0 => open.to_string(),
        n => format!("{open} (+{n} on edges)"),
    };
    let class_lines: Vec<String> = classes(state)
        .iter()
        .map(|(class, count)| format!("  {class}: {count} instance(s)"))
        .collect();
    format!(
        "Domain: {}\nCommit: {}\nNodes: {}\nOpen questions: {}\nSkills: {}\nDecisions: {}\n\
         Vector index: {}\nIndex freshness: {}\nClasses:\n{}",
        state.domain,
        state.commit,
        state.nodes.len(),
        open,
        state.skills.len(),
        state.decisions.len(),
        match &state.retrieval {
            #[cfg(feature = "vector-read")]
            super::Retrieval::Vector(idx) =>
                format!("{} row(s), model {}", idx.rows.len(), idx.model_id),
            #[cfg(all(feature = "vector-read", feature = "s3-vectors"))]
            super::Retrieval::Remote(r) => format!(
                "remote — {}, corpus {}, model {}",
                r.index.describe(),
                r.corpus,
                r.model_id
            ),
            super::Retrieval::NoIndex => "absent (no_index)".to_string(),
            #[cfg(not(feature = "vector-read"))]
            super::Retrieval::NoVectorSupport =>
                "present, unreadable by this build (no_vector_support)".to_string(),
        },
        // The same fact the handshake reports, from the same `stale_index()`. This resource
        // and `capabilities.corpus` are two renderings of one answer to "which corpus is
        // this", and the point of #424 is that they stop being two different answers.
        match (state.stale_index(), &state.indexed_commit) {
            (None, _) => "unknown — no working repository to compare against".to_string(),
            (Some(true), Some(indexed)) => {
                format!("STALE — index built at {indexed}, HEAD is {}", state.commit)
            }
            (Some(_), None) => "no index".to_string(),
            (Some(false), Some(_)) => "current".to_string(),
        },
        class_lines.join("\n"),
    )
}

#[cfg(test)]
mod tests {
    use super::super::tests::test_state;
    use super::*;

    #[test]
    fn list_includes_all_five_resource_kinds() {
        let state = test_state();
        let result = list(&state);
        let uris: Vec<String> = result["resources"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["uri"].as_str().unwrap().to_string())
            .collect();
        assert!(uris.contains(&"yidam://graph/summary".to_string()));
        assert!(uris.contains(&"yidam://corpus/concept".to_string()));
        assert!(uris.contains(&"yidam://corpus/concept/knowledge-graph".to_string()));
        assert!(uris.contains(&"yidam://skills/my-skill".to_string()));
        assert!(uris.contains(&"yidam://decisions/adr-1".to_string()));
    }

    #[test]
    fn read_instance_returns_yaml_source() {
        let state = test_state();
        let result = read(&state, "yidam://corpus/concept/knowledge-graph").unwrap();
        let text = result["contents"][0]["text"].as_str().unwrap();
        assert!(text.contains("label: Knowledge graph"));
    }

    #[test]
    fn read_class_lists_instances() {
        let state = test_state();
        let result = read(&state, "yidam://corpus/concept").unwrap();
        let text = result["contents"][0]["text"].as_str().unwrap();
        assert!(text.contains("Knowledge graph"));
        assert!(text.contains("concept/traversal"));
    }

    #[test]
    fn read_graph_summary_counts_open_questions() {
        let state = test_state();
        let result = read(&state, "yidam://graph/summary").unwrap();
        let text = result["contents"][0]["text"].as_str().unwrap();
        assert!(text.contains("Nodes: 2"));
        assert!(text.contains("Open questions: 1"));
    }

    #[test]
    fn read_unknown_uri_errors() {
        let state = test_state();
        assert!(read(&state, "yidam://corpus/nope/nothing").is_err());
        assert!(read(&state, "other://x").is_err());
    }

    /// The code the contract gives a URI that names nothing here, whichever way it does not.
    #[test]
    fn an_unknown_uri_is_refused_with_the_declared_error() {
        let mut state = test_state();
        for uri in [
            "yidam://corpus/nope",
            "yidam://corpus/nope/nothing",
            "yidam://skills/nope",
            "yidam://decisions/nope",
            "yidam://graph/nope",
            "yidam://producer/node/concept/knowledge-graph",
            "yidam://corpus/concept/knowledge-graph@abc123",
            "other://x",
            "",
        ] {
            let refused = served(&mut state, "resources/read", json!({ "uri": uri })).unwrap_err();
            assert_eq!(refused.code, -32602, "{uri:?}: {}", refused.message);
        }
        let no_uri = served(&mut state, "resources/read", json!({})).unwrap_err();
        assert_eq!(no_uri.code, -32602);
    }

    /// The two halves of this surface, held to each other.
    ///
    /// `list` writes the frozen spelling and `read` parses through the grammar, which is only
    /// safe while they agree about every URI. Nothing asserted that before: the chain of
    /// `strip_prefix` calls this replaces was written to match what `list` emitted, and a
    /// divergence between them would have shown up as a client 404 rather than as a red test.
    #[test]
    fn every_uri_the_listing_offers_is_one_the_reader_resolves() {
        let state = test_state();
        let listed = list(&state);
        let uris: Vec<String> = listed["resources"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["uri"].as_str().unwrap().to_string())
            .collect();
        assert!(
            uris.len() >= 5,
            "the listing has to offer something: {uris:?}"
        );
        for uri in &uris {
            assert!(read(&state, uri).is_ok(), "listed but unreadable: {uri}");
        }
    }

    /// What `method` answers over the dispatch a client reaches, not the function behind it.
    fn served(state: &mut ServerState, method: &str, params: Value) -> Result<Value, RpcError> {
        super::super::handle(state, method, &params)
    }

    fn strings(listing: &Value, array: &str, key: &str) -> Vec<String> {
        listing[array]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry[key].as_str().unwrap().to_string())
            .collect()
    }

    /// The values under which `template` expands to `uri`, or `None` when it cannot.
    ///
    /// Segment by segment: a literal has to be equal, and a `{variable}` takes one whole
    /// non-empty segment, which is all a level 1 expression can produce.
    fn bind(template: &str, uri: &str) -> Option<BTreeMap<String, String>> {
        let (shape, given): (Vec<&str>, Vec<&str>) =
            (template.split('/').collect(), uri.split('/').collect());
        if shape.len() != given.len() {
            return None;
        }
        let mut values = BTreeMap::new();
        for (part, value) in shape.iter().zip(&given) {
            match part.strip_prefix('{').and_then(|p| p.strip_suffix('}')) {
                Some(var) if !value.is_empty() => {
                    values.insert(var.to_string(), value.to_string());
                }
                Some(_) => return None,
                None if part == value => {}
                None => return None,
            }
        }
        Some(values)
    }

    /// RFC 6570 simple string expansion, as a client performs it: each `{variable}` becomes its
    /// value with every byte outside the unreserved set percent-encoded.
    fn expand(template: &str, values: &BTreeMap<String, String>) -> String {
        let mut out = template.to_string();
        for (var, value) in values {
            let encoded: String = value
                .bytes()
                .map(|b| match b {
                    b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                        (b as char).to_string()
                    }
                    other => format!("%{other:02X}"),
                })
                .collect();
            out = out.replace(&format!("{{{var}}}"), &encoded);
        }
        out
    }

    /// The contract's `resources` section (#2604).
    fn declared() -> &'static Value {
        &super::super::tools::contract()["resources"]
    }

    /// The templates served are the ones the contract declares, no more and no fewer, each
    /// under its name and type. A changed template needs a changed contract.
    #[test]
    fn the_templates_are_the_ones_the_contract_declares() {
        let row = |entry: &Value| json!([entry["name"], entry["mimeType"]]);
        let ours: BTreeMap<String, Value> = templates()["resourceTemplates"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| (t["uriTemplate"].as_str().unwrap().to_string(), row(t)))
            .collect();
        assert_eq!(ours.len(), SHAPES.len(), "two shapes share a template");
        let theirs: BTreeMap<String, Value> = declared()["templates"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(template, entry)| (template.clone(), row(entry)))
            .collect();
        assert_eq!(ours, theirs);
    }

    /// The `resources/*` and `prompts/*` methods answered are the five declared. The arms are
    /// read from the dispatch's source, since no call can show that a sixth is not there.
    #[test]
    fn the_methods_are_the_ones_the_contract_declares() {
        let source = include_str!("mod.rs").replace("\r\n", "\n");
        let dispatch = source.split("\nfn answered_as(").nth(1).unwrap();
        let dispatch = dispatch.split("\n}\n").next().unwrap();
        let mut ours: Vec<&str> = dispatch
            .split('"')
            .filter(|s| s.starts_with("resources/") || s.starts_with("prompts/"))
            .collect();
        ours.sort_unstable();
        let mut theirs: Vec<&str> = declared()["methods"]
            .as_array()
            .unwrap()
            .iter()
            .map(|m| m.as_str().unwrap())
            .collect();
        theirs.sort_unstable();
        assert_eq!(ours, theirs);

        let mut state = test_state();
        for method in theirs {
            if let Err(e) = served(&mut state, method, json!({})) {
                assert_ne!(e.code, -32601, "{method} is declared and not answered");
            }
        }
    }

    /// Every template the server lists is one it reads (#1677).
    ///
    /// Each is filled with the values of a URI the listing offers, so the value is one the
    /// corpus holds, and what comes out is read through the same dispatch a client uses.
    #[test]
    fn every_template_the_server_lists_expands_to_a_resource_it_reads() {
        let mut state = test_state();
        let listed = served(&mut state, "resources/templates/list", json!({})).unwrap();
        let offered = strings(
            &served(&mut state, "resources/list", json!({})).unwrap(),
            "resources",
            "uri",
        );

        for entry in listed["resourceTemplates"].as_array().unwrap() {
            let template = entry["uriTemplate"].as_str().unwrap();
            for key in ["name", "description", "mimeType"] {
                assert!(
                    entry[key].as_str().is_some_and(|s| !s.is_empty()),
                    "{template} states no {key}: {entry}"
                );
            }
            let real: Vec<_> = offered.iter().filter_map(|u| bind(template, u)).collect();
            assert!(
                !real.is_empty(),
                "the fixture holds no value to fill {template} with, so it went untested"
            );
            for values in real {
                let uri = expand(template, &values);
                let read = served(&mut state, "resources/read", json!({"uri": uri}))
                    .unwrap_or_else(|e| panic!("{template} expands to {uri}: {}", e.message));
                assert_eq!(read["contents"][0]["uri"], uri.as_str());
                assert_eq!(
                    read["contents"][0]["mimeType"], entry["mimeType"],
                    "{template} promises one type and {uri} is served as another"
                );
            }
        }
    }

    /// The other direction: a URI the listing offers is one template filled in, or has no
    /// variable in it. A listed shape with no template is the gap `[]` used to be.
    #[test]
    fn every_uri_the_listing_offers_is_fixed_or_one_template_filled_in() {
        let state = test_state();
        let templates = strings(&templates(), "resourceTemplates", "uriTemplate");
        let mut fixed = BTreeMap::new();
        for resource in list(&state)["resources"].as_array().unwrap() {
            let uri = resource["uri"].as_str().unwrap().to_string();
            let fits: Vec<&String> = templates
                .iter()
                .filter(|t| bind(t, &uri).is_some())
                .collect();
            match fits.as_slice() {
                [] => {
                    fixed.insert(uri, resource["mimeType"].clone());
                }
                [_one] => {}
                several => panic!("{uri} is an expansion of each of {several:?}"),
            }
        }
        let declared: BTreeMap<String, Value> = declared()["fixed"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(uri, entry)| (uri.clone(), entry["mimeType"].clone()))
            .collect();
        assert_eq!(fixed, declared);
    }

    /// The reader takes its shapes from the table the templates are written from, and this
    /// holds it to that: every spelling of every kind, at every arity near a real one.
    ///
    /// Several spellings reach one shape — `yidam://corpus/skill/x` is the skill `x` — so what
    /// is compared is the kind and arity the reader settled on, not the string.
    #[test]
    fn the_reader_accepts_no_shape_the_templates_leave_out() {
        let templates = strings(&templates(), "resourceTemplates", "uriTemplate");
        let heads = [
            "corpus",
            "skills",
            "decisions",
            "corpus/node",
            "corpus/crate",
            "corpus/catalog",
            "corpus/skill",
            "corpus/decision",
            "corpus/issue",
        ];
        let mut accepted = 0;
        for head in heads {
            for path in ["a", "a/b", "a/b/c"] {
                let uri = format!("yidam://{head}/{path}");
                let (kind, arity) = match parse_resource(&uri) {
                    Some(Resource::Thing(r)) => (r.kind, r.segments().len()),
                    Some(Resource::Collection(class)) => (Kind::Node, class.split('/').count()),
                    Some(Resource::Report(_)) => panic!("{uri} is no report"),
                    None => continue,
                };
                accepted += 1;
                let shape = Shape::serving(kind, arity)
                    .unwrap_or_else(|| panic!("{uri} is read, and no shape says so"));
                assert!(
                    templates.contains(&shape.uri_template()),
                    "{uri} is read as {}, which no template describes",
                    shape.uri_template()
                );
            }
        }
        assert!(accepted >= 4, "the sweep reached {accepted} readable URIs");
    }

    /// The five frozen URIs, each landing in the case that serves it.
    #[test]
    fn each_frozen_uri_lands_in_the_case_that_serves_it() {
        assert!(matches!(
            parse_resource("yidam://graph/summary"),
            Some(Resource::Report(ref n)) if n == "summary"
        ));
        assert!(matches!(
            parse_resource("yidam://corpus/concept"),
            Some(Resource::Collection(ref c)) if c == "concept"
        ));
        for (uri, kind, path) in [
            (
                "yidam://corpus/concept/knowledge-graph",
                Kind::Node,
                "concept/knowledge-graph",
            ),
            ("yidam://skills/my-skill", Kind::Skill, "my-skill"),
            ("yidam://decisions/adr-1", Kind::Decision, "adr-1"),
        ] {
            match parse_resource(uri) {
                Some(Resource::Thing(r)) => {
                    assert_eq!((r.kind, r.path.as_str()), (kind, path), "{uri}")
                }
                other => panic!("{uri} read as {other:?}"),
            }
        }
    }

    /// The decision not to add a corpus slot, as a refusal rather than an absence.
    #[test]
    fn a_uri_naming_another_corpus_is_refused_rather_than_served_from_this_one() {
        let state = test_state();
        assert_eq!(parse_resource("yidam://producer/node/concept/thing"), None);
        assert!(read(&state, "yidam://producer/node/concept/knowledge-graph").is_err());
        // …and the same node without the corpus is served, so the refusal is about the slot.
        assert!(read(&state, "yidam://corpus/concept/knowledge-graph").is_ok());
    }

    /// A class whose name the grammar would refuse to *write* is still served.
    #[test]
    fn a_class_outside_the_slug_rule_is_still_addressable() {
        let uri = "yidam://corpus/NonConformance/DIS-2024-0447";
        match parse_resource(uri) {
            Some(Resource::Thing(r)) => {
                assert_eq!(r.path, "NonConformance/DIS-2024-0447");
                assert!(
                    !yidam_core::uri::reference_conforms(&r),
                    "the point of this test is that it does not conform and is served anyway"
                );
            }
            other => panic!("{uri} read as {other:?}"),
        }
    }

    /// A pin and a property path are meaningful in a reference and not on this surface.
    #[test]
    fn a_revision_or_a_property_path_is_not_a_resource() {
        assert_eq!(
            parse_resource("yidam://corpus/concept/knowledge-graph@abc123"),
            None
        );
        assert_eq!(
            parse_resource("yidam://corpus/concept/knowledge-graph#label"),
            None
        );
    }
}
