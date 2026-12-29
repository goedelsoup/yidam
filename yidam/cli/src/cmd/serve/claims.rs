//! The claims a corpus makes: `open_questions`, `claims`, `licensed_edges`, `check_subject`,
//! `check_citation` and `claim_tags`.

use serde_json::{json, Value};

use super::graph::class_argument;
use super::refusal::{Code, Refusal};
use super::resolve::{aliases_json, find_node};
use super::resources::has_open_claim;
use super::tools::internal;
use super::ServerState;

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
pub(super) fn open_questions(state: &ServerState) -> Value {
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
pub(super) fn claims(state: &ServerState, args: &Value) -> Value {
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
pub(super) fn licensed_edges(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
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
pub(super) fn check_subject(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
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
pub(super) fn check_citation(state: &ServerState, args: &Value) -> Result<Value, Refusal> {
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
pub(super) fn claim_tags() -> Value {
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

#[cfg(test)]
mod tests {
    use super::super::tests::test_state;
    use super::super::tools::tests::{aliased_state, call_ok};
    use super::super::tools::{call, capabilities, contract, list};
    use super::*;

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
    fn open_questions_flags_question_labels() {
        let mut state = test_state();
        let result = call_ok(&mut state, "open_questions", json!({}));
        let qs = result["open_questions"].as_array().unwrap();
        assert_eq!(qs.len(), 1);
        assert_eq!(qs[0]["id"], "concept/traversal");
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
