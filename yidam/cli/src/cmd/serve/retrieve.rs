//! The `retrieve` tool: snippets, matched aliases, and the vector, keyword and fused rankings.

use serde_json::{json, Value};

use super::refusal::{Code, Refusal};
use super::resolve::{find_any_node, find_node, node_aliases};
#[cfg(feature = "vector-read")]
use super::tools::internal;
#[cfg(feature = "vector-read")]
use super::Retrieval;
use super::ServerState;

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

#[cfg(test)]
mod tests {
    use super::super::tests::test_state;
    use super::super::tools::tests::{aliased_state, call_ok, node};
    use super::*;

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

    /// A class filter naming no declared class is refused before anything is searched.
    ///
    /// The bug this closes is not that the answer was empty — it is that the answer was empty
    /// and said nothing was wrong, which reads to a caller as a true negative. Searching first
    /// and diagnosing after would have produced `class-unpopulated`, i.e. a sentence about the
    /// corpus in answer to a typo.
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
}
