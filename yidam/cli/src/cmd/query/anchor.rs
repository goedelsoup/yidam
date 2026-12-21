//! Resolving a similarity anchor to entry nodes — #263's hybrid anchoring.
//!
//! `class~"…"` enters the graph by meaning and leaves it by typed edge. That pairing is the
//! mechanism `docs/research/system` argues for and the one `serve --mcp` did not have: an
//! agent asking about a corpus got top-*k* retrieval, which is a scan, from a system whose
//! whole argument is that a scan is the wrong shape.
//!
//! # Three rules, and what each one is protecting
//!
//! **Each corpus is entered through its own rows.** A query runs once per corpus, and its
//! anchor is resolved once per corpus too (#2348): this repository's entries come from rows
//! with no `origin`, an installed dependency's from rows naming that package, each matched
//! against that corpus's own nodes of the classes *its own* ontology narrowed the step to.
//! `k` counts per corpus — the report says so in `k_per` — because each corpus's walk starts
//! from its own entries and a shared top-*k* would let one corpus's ranking starve another's
//! walk of anything to start from. A local index holds the rows of installed dependencies
//! beside this corpus's own (#2333), so a local query still refuses a row that carries
//! `origin`, before `k` is counted.
//!
//! **The anchor is class-qualified.** Enforced by [`super::lang`], for the reason RFC-0018
//! gives: a hop's verdict depends on the source class's `edge_policy`, so a bare anchor could
//! not be typechecked before it ran. Here that shows up as `classes` — the step's narrowed
//! set — being a filter on candidates rather than a check applied afterwards, so `k` counts
//! nodes of the right class.
//!
//! **The anchor degrades and says so.** In a build without the index, or against a corpus
//! with none, this falls through to the same keyword scorer `retrieve` falls through to, and
//! the report carries `degraded`, `degraded_reason` and the repair. `bench` refuses instead —
//! a measurement of anchored traversal against a keyword baseline measures nothing — and that
//! difference is deliberate: a query answering worse is useful, a benchmark answering worse is
//! a false number. A spanning anchor degrades as a whole: every corpus falls back to the
//! keyword scorer over its own candidates, so the one `degraded` flag is true of every entry.

use super::exec::id_of;
use crate::cmd::lint::checks::class_of;
use crate::corpus::Node;
use crate::retrieval::Retrieval;

/// What `k` counts, as the report says it: entries per corpus, on a local query as on a
/// spanning one — a local query is the case with one corpus.
pub const K_PER: &str = "corpus";

/// One corpus an anchor may enter: this repository's, or an installed dependency's.
pub struct Corpus<'a> {
    /// `None` for this repository, the package name for a dependency — the value a row of
    /// the local index carries in `origin` for the same corpus.
    pub origin: Option<&'a str>,
    pub nodes: &'a [Node],
    /// Repo-relative for this repository, `corpus` for a dependency: the prefix node ids are
    /// stripped of, as [`super::Foreign::corpus_dir`] says.
    pub corpus_dir: &'a str,
    /// The anchored step's classes, as this corpus's own ontology narrowed them.
    pub classes: &'a [String],
}

impl Corpus<'_> {
    /// The key a row of the local index is matched to a node by, or `None` when the row is
    /// not this corpus's.
    ///
    /// A local row's `path` is the node's `rel` as it stands. A dependency's row is spelled
    /// `.yidam/tonpa/<pkg>/corpus/<class>/<name>.yml` for a fetched dependency and a path one
    /// alike (`embed`'s spelling, #2333), and that dependency's node's `rel` is the part after
    /// `<pkg>/`, because its nodes are loaded relative to the corpus directory's parent.
    #[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
    fn key<'h>(&self, hit: &'h crate::retrieval::Hit) -> Option<&'h str> {
        if hit.origin.as_deref() != self.origin {
            return None;
        }
        match self.origin {
            None => Some(hit.path.as_str()),
            Some(pkg) => hit
                .path
                .strip_prefix(".yidam/tonpa/")?
                .strip_prefix(pkg)?
                .strip_prefix('/'),
        }
    }

    /// The id an entry is reported under: bare for this repository, `pkg::class/name.yml`
    /// for a dependency — the id the same node carries in `results`.
    fn qualified(&self, id: &str) -> String {
        match self.origin {
            None => id.to_string(),
            Some(pkg) => format!("{pkg}::{id}"),
        }
    }

    /// Whether this corpus holds a node the anchored step could enter through.
    fn has_candidates(&self) -> bool {
        self.nodes
            .iter()
            .any(|n| self.classes.contains(&class_of(n)))
    }
}

/// Why a spanning anchor cannot be resolved against this index, or `None` when it can.
///
/// Two states, each named in the message: a remote index, which holds this corpus's rows
/// alone because `index-push` sends `corpus.arrow` and nothing else; and a local index that
/// holds no row for a dependency the step could enter — one installed since the last
/// `index-build`, or every one while `tonpa.toml` turns `merge_imported_index` off. Either
/// way a dependency could be entered only by keyword while this corpus is entered by
/// meaning, and one report would then carry two retrievals under one `degraded` flag.
///
/// An index that cannot be used at all is not refused here: that is the keyword fallback,
/// and it spans as it degrades — every corpus, by keyword, said once.
pub fn unspannable(retrieval: &Retrieval, corpora: &[Corpus]) -> Option<String> {
    let foreign: Vec<&Corpus> = corpora
        .iter()
        .filter(|c| c.origin.is_some() && c.has_candidates())
        .collect();
    if foreign.is_empty() {
        return None;
    }
    // Unused in the light build, which holds no index to ask: its anchor always degrades.
    #[cfg_attr(not(feature = "vector-read"), allow(unused_variables))]
    let names = |cs: &[&Corpus]| {
        cs.iter()
            .filter_map(|c| c.origin.map(|o| format!("`{o}`")))
            .collect::<Vec<_>>()
            .join(", ")
    };
    match retrieval {
        #[cfg(all(feature = "vector-read", feature = "s3-vectors"))]
        Retrieval::Remote(_) => Some(format!(
            "the remote index `[index.remote]` declares holds this corpus's rows alone — \
             `index-push` sends no dependency's — so an anchor cannot enter {} by meaning. \
             Enter at the class and filter with a predicate, or drop `--across`.",
            names(&foreign)
        )),
        #[cfg(feature = "vector-read")]
        Retrieval::Vector(index) => {
            let unindexed: Vec<&Corpus> = foreign
                .into_iter()
                .filter(|c| !index.rows.iter().any(|r| r.origin.as_deref() == c.origin))
                .collect();
            (!unindexed.is_empty()).then(|| {
                format!(
                    "the vector index holds no rows for {}, so an anchor cannot enter it by \
                     meaning. Run `yidam embed && yidam index build` with `tonpa.toml`'s \
                     `[index] merge_imported_index` on, or drop `--across`.",
                    names(&unindexed)
                )
            })
        }
        _ => None,
    }
}

/// One entry node, with the score that chose it.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Entry {
    /// Qualified `pkg::class/name.yml` when the entry is a dependency's, as in `results`.
    pub node: String,
    /// The corpus this entry is in: null for this repository, the package name for an
    /// installed dependency. Present on every entry, as on every result row.
    pub origin: Option<String>,
    /// Narrowed on the way out, so this report reads the same on both surfaces that publish
    /// it. See [`crate::retrieval::serialize_score`] for what diverged and why #1026 is what
    /// found it.
    #[serde(serialize_with = "crate::retrieval::serialize_score")]
    pub score: f32,
}

/// What the anchor did, as the report carries it.
///
/// `degraded` and `degraded_reason` are the MCP `retrieve` keys by name and by discipline —
/// present always, `degraded_reason` null exactly when `degraded` is false — and the reason
/// strings come from [`Retrieval::degraded_reason`], not from a second list here. RFC-0018
/// calls this borrowing rather than reuse: these are fields on an RFC-0016 payload, not on a
/// `tools/call` result, and the only thing genuinely shared is the vocabulary.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Anchor {
    /// Which step anchored. Always 0 today — an anchor is an entry — and carried anyway so a
    /// consumer never has to assume it.
    pub step: usize,
    pub text: String,
    /// The most entries each corpus contributes — see [`Self::k_per`].
    pub k: usize,
    /// What `k` counted: always `corpus` ([`K_PER`]). A spanning anchor opens on up to `k`
    /// entries in each corpus it entered, not `k` across all of them, so `entries` can hold
    /// more than `k`. Carried on a local query too, where it is the same statement about one
    /// corpus, so a consumer never reads the width off the scope.
    pub k_per: &'static str,
    pub degraded: bool,
    pub degraded_reason: Option<&'static str>,
    /// What to do about it, or null. Null exactly when `degraded` is false.
    pub repair: Option<&'static str>,
    /// The entry nodes: this repository's first, then each dependency's in the order the
    /// query ran them, each corpus's best first. Present so what the query anchored on is
    /// always visible; an anchor that landed somewhere surprising is the first thing to check
    /// when the answer is surprising.
    pub entries: Vec<Entry>,
}

/// The report, and one entry set per corpus in the order they were given.
pub struct Resolved {
    pub anchor: Anchor,
    pub corpora: Vec<Entered>,
}

/// One corpus's entry set, plus what producing it cost.
pub struct Entered {
    /// Entry ids in score order — the order the walk starts in. Unqualified: they are ids in
    /// the corpus the walk runs over.
    pub entries: Vec<String>,
    /// Nodes whose content the resolution had to read, for [`super::exec::Cost::nodes_read`].
    ///
    /// **The two paths cost differently, and that is the point.** A vector anchor reads the
    /// `k` nodes it returns: the embeddings were computed at index time and the walk opens
    /// nothing else. The keyword fallback has to read every candidate node's text to score
    /// it, which is a scan of the class — so a degraded anchor costs what a scan costs, and
    /// the cost block says so without anyone having to notice the flag.
    pub read: Vec<String>,
}

/// Resolve `text` to at most `k` entry nodes in each corpus, of the classes that corpus's own
/// ontology narrowed the step to.
///
/// `corpora` is this repository's corpus alone on a local query, and it followed by every
/// dependency the query runs over on a spanning one. The caller asks [`unspannable`] first:
/// a corpus this index holds no rows for is refused there rather than entered here.
///
/// Never fails into an empty result: an anchor that resolves to nothing comes back with no
/// entries and a report that still says which path ran and why, which is the same rule the
/// rest of this surface follows — an empty answer must be distinguishable from a broken one.
pub fn resolve(
    retrieval: &Retrieval,
    step: usize,
    text: &str,
    k: usize,
    corpora: &[Corpus],
) -> Result<Resolved, String> {
    // The vector arm can find, on its first search, that the index was built in a space this
    // binary does not embed into — which `Retrieval` cannot know at load time without paying
    // to load the model. So the reason starts as what the retrieval state declares and is
    // overridden by what the search discovered.
    //
    // `unused_mut` in the light build is correct there and not worth a second code path: that
    // build never embeds, so it can never reach the override.
    #[cfg_attr(not(feature = "vector-read"), allow(unused_mut))]
    let mut reason = retrieval.degraded_reason();
    #[cfg_attr(not(feature = "vector-read"), allow(unused_mut))]
    let mut repair = retrieval.repair();
    let keyword = || {
        corpora
            .iter()
            .map(|c| keyword_entries(text, k, c))
            .collect::<Vec<_>>()
    };
    let per_corpus = match retrieval {
        #[cfg(feature = "vector-read")]
        Retrieval::Vector(index) => {
            let searched = search_each(corpora, |corpus| {
                search_index(
                    |filter, residual| {
                        crate::retrieval::vector::search(index, text, k, filter, residual)
                    },
                    corpus,
                )
            })?;
            degrade_or(searched, &mut reason, &mut repair, keyword)
        }
        #[cfg(all(feature = "vector-read", feature = "s3-vectors"))]
        Retrieval::Remote(remote) => {
            // This corpus alone, even where the index holds several (#835). An anchor's whole
            // job is to enter a graph a walk here runs over: the residual rejects any row that
            // does not resolve to one of the given corpora's nodes, so a row of a corpus that
            // merely shares the bucket could only ever be fetched and discarded. A remote index
            // holds no installed dependency's rows, which is why a spanning anchor against one
            // is refused by [`unspannable`] before it reaches this arm.
            let ids = remote.corpora(&[]);
            let searched = search_each(corpora, |corpus| {
                search_index(
                    |filter, residual| {
                        crate::retrieval::remote::search(remote, text, k, &ids, filter, residual)
                    },
                    corpus,
                )
            })?;
            degrade_or(searched, &mut reason, &mut repair, keyword)
        }
        _ => keyword(),
    };

    let mut entries = Vec::new();
    let mut entered = Vec::with_capacity(corpora.len());
    for (corpus, (found, read)) in corpora.iter().zip(per_corpus) {
        entered.push(Entered {
            entries: found.iter().map(|e| e.node.clone()).collect(),
            read,
        });
        entries.extend(found.into_iter().map(|e| Entry {
            node: corpus.qualified(&e.node),
            origin: corpus.origin.map(str::to_string),
            score: e.score,
        }));
    }
    Ok(Resolved {
        anchor: Anchor {
            step,
            text: text.to_string(),
            k,
            k_per: K_PER,
            degraded: reason.is_some(),
            degraded_reason: reason,
            repair,
            entries,
        },
        corpora: entered,
    })
}

/// Every corpus's vector entries, or the first reason one of them could not have any.
///
/// All or none, because the report has one `degraded` flag: a corpus entered by keyword
/// beside one entered by meaning would make that flag false of half the entries. In practice
/// the reasons are the index's and the model's, so the first corpus finds them and the rest
/// are never asked.
#[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
fn search_each(
    corpora: &[Corpus],
    mut search: impl FnMut(&Corpus) -> Result<Anchored, String>,
) -> Result<Spanned, String> {
    let mut found = Vec::with_capacity(corpora.len());
    for corpus in corpora {
        match search(corpus)? {
            Anchored::Found(entries) => found.push(entries),
            Anchored::Degraded(why, how) => return Ok(Spanned::Degraded(why, how)),
        }
    }
    Ok(Spanned::Found(found))
}

/// Nodes of a candidate class, keyed by the path a row of the index records for them.
///
/// Keyed by `Node::rel` and matched against what [`Corpus::key`] makes of `VectorRow::path`
/// — both are `strip_prefix` of the same walk, so they agree on separator and case on any one
/// platform. A row that resolves to no node here is a catalog source or an index built before
/// a file moved, and either way it is not a node this query may enter through.
#[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
fn candidates<'a>(corpus: &Corpus<'a>) -> std::collections::BTreeMap<&'a str, &'a Node> {
    corpus
        .nodes
        .iter()
        .filter(|n| corpus.classes.contains(&class_of(n)))
        .map(|n| (n.rel.as_str(), n))
        .collect()
}

/// What a step resolved to in one corpus: its entries, under the corpus's own unqualified
/// ids, and the nodes reading them charged.
#[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
type Entries = (Vec<Entry>, Vec<String>);

/// A vector step's outcome in one corpus: what it found, or the frozen reason it could not.
#[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
enum Anchored {
    Found(Entries),
    /// `(degraded_reason, repair)` — both frozen strings from [`crate::retrieval`], never
    /// composed here. Two copies of "why is retrieval degraded" is two answers to one
    /// question, which is the whole argument `retrieval/mod.rs` opens with.
    Degraded(&'static str, &'static str),
}

/// [`Anchored`], over every corpus: each one's entries, or the reason none has any.
#[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
enum Spanned {
    Found(Vec<Entries>),
    Degraded(&'static str, &'static str),
}

/// Fold a [`Spanned`] into entries, recording the reason when it degraded.
#[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
fn degrade_or(
    searched: Spanned,
    reason: &mut Option<&'static str>,
    repair: &mut Option<&'static str>,
    fallback: impl FnOnce() -> Vec<Entries>,
) -> Vec<Entries> {
    match searched {
        Spanned::Found(found) => found,
        Spanned::Degraded(why, how) => {
            *reason = Some(why);
            *repair = Some(how);
            fallback()
        }
    }
}

/// Run one backend's search and resolve its hits to nodes this step may enter through in one
/// corpus.
///
/// `search` is passed rather than the backend, so the local and remote arms differ in one
/// expression rather than in a copy of everything after it.
///
/// **The class set is pushed, as a claim about nodes.** RFC-0033 §4.5 passed
/// [`crate::retrieval::Filter::any()`] here and did the whole narrowing locally, on a premise
/// it stated and could not hold: a row's `class` was written by whatever `yidam embed` wrote
/// when the index was built, a node's class is computed now, the two agree today and nothing
/// held them to it. [`crate::retrieval::Filter::nodes_of`] is that premise made into a
/// question the index answers — see [`crate::retrieval::Filter::as_applied`] for how, and for
/// why an index that answers "no" leaves this function doing exactly what it did before.
///
/// The residual is unchanged and stays authoritative whichever way the index answered: a row
/// may be of the right class and still belong to another corpus, a catalog source, or a file
/// that has since moved.
#[cfg_attr(not(feature = "vector-read"), allow(dead_code))]
fn search_index(
    search: impl FnOnce(
        &crate::retrieval::Filter,
        &dyn Fn(&crate::retrieval::Hit) -> bool,
    ) -> Result<crate::retrieval::Searched, String>,
    corpus: &Corpus,
) -> Result<Anchored, String> {
    let candidates = candidates(corpus);
    // The ownership test is applied during the search rather than after truncation: `k` must
    // count nodes the step could actually match in this corpus, or a `k` of 1 against a corpus
    // whose nearest row is of another class — or another corpus — resolves to nothing and
    // looks like a miss.
    //
    // `origin` first, and on its own account ([`Corpus::key`]). A dependency's row sits under
    // `.yidam/tonpa/` and so matches no local candidate today, but that is a fact about how
    // `embed` spells a path; the row saying whose it is is the fact this rule is about (#2333).
    let residual = |hit: &crate::retrieval::Hit| {
        corpus
            .key(hit)
            .is_some_and(|key| candidates.contains_key(key))
    };
    let searched = search(
        &crate::retrieval::Filter::nodes_of(corpus.classes),
        &residual,
    )?;

    let hits = match searched {
        crate::retrieval::Searched::Hits(hits) => hits,
        crate::retrieval::Searched::SpaceMismatch => {
            return Ok(Anchored::Degraded(
                crate::retrieval::STALE_CONTRACT,
                crate::retrieval::STALE_CONTRACT_REPAIR,
            ))
        }
        #[cfg(feature = "s3-vectors")]
        crate::retrieval::Searched::Unavailable(_why) => {
            return Ok(Anchored::Degraded(
                crate::retrieval::REMOTE_UNAVAILABLE,
                crate::retrieval::REMOTE_UNAVAILABLE_REPAIR,
            ))
        }
        crate::retrieval::Searched::ModelUnavailable(_why) => {
            return Ok(Anchored::Degraded(
                crate::retrieval::MODEL_UNAVAILABLE,
                crate::retrieval::MODEL_UNAVAILABLE_REPAIR,
            ))
        }
    };

    // One entry per node, already: `finish` groups a long node's passages and keeps its best
    // (RFC-0060 §2.3), so `hits` names each path once. An entry carries no text, so the
    // ordinal of the passage that scored has nothing here to point into, and is not reported.
    let entries: Vec<Entry> = hits
        .iter()
        .filter_map(|hit| {
            let node = candidates.get(corpus.key(hit)?)?;
            Some(Entry {
                node: id_of(node, corpus.corpus_dir),
                origin: None,
                score: hit.score,
            })
        })
        .collect();
    let read = entries.iter().map(|e| e.node.clone()).collect();
    Ok(Anchored::Found((entries, read)))
}

/// The fallback: the same scorer `retrieve` degrades to, over one corpus's candidates.
///
/// Composed first and scored second, because BM25 reads the *set* — `retrieval::Bm25::over`
/// says why, and says why the set here is the right one to read. It is the step's candidate
/// classes in the one corpus this walk runs over, where `retrieve`'s reaches every installed
/// dependency at once, so the same term carries a different weight in the two arms. That
/// follows from the candidate sets differing, and they differ because an anchor is an entry:
/// each corpus's walk starts from its own entries, and a set wider than the corpus would
/// weight a term by documents that walk can never contain.
fn keyword_entries(text: &str, k: usize, corpus: &Corpus) -> Entries {
    let mut read = Vec::new();
    let mut candidates: Vec<(String, String)> = Vec::new();
    for node in corpus
        .nodes
        .iter()
        .filter(|n| corpus.classes.contains(&class_of(n)))
    {
        let id = id_of(node, corpus.corpus_dir);
        // Charged whether it scores or not. Rejecting a node still means having read it, and
        // a fallback that only charged for its hits would look cheaper the worse it did.
        read.push(id.clone());
        // `node.text` and not a re-read of `node.path`: at a past commit the path names a
        // file whose current contents are a different revision's, and scoring against those
        // would anchor the query in the wrong year.
        let haystack = format!(
            "{} {} {}",
            node.inst.label.as_deref().unwrap_or_default(),
            node.inst.description.as_deref().unwrap_or_default(),
            node.text
        )
        .to_lowercase();
        candidates.push((id, haystack));
    }
    let bm25 = crate::retrieval::Bm25::over(text, candidates.iter().map(|(_, h)| h.as_str()));
    let mut scored: Vec<Entry> = candidates
        .iter()
        .filter_map(|(id, haystack)| {
            bm25.score(haystack).map(|score| Entry {
                node: id.clone(),
                origin: None,
                score,
            })
        })
        .collect();
    // Ties break on the id: corpus order would do here, but an anchor's entries are the one
    // ordering in this surface that is *not* corpus order, and two orderings that agree only
    // by accident is how a golden starts pinning the filesystem.
    scored.sort_by(|a, b| {
        b.score
            .total_cmp(&a.score)
            .then_with(|| a.node.cmp(&b.node))
    });
    scored.truncate(k);
    (scored, read)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::corpus::Overlay;
    use crate::walk::walk_corpus_instances;

    /// The score reads the same whether this report is written as text or built as a value.
    ///
    /// `yidam query --format json` takes the first path and the MCP `query` tool takes the
    /// second, and an `f32` widened to an `f64` by [`serde_json::to_value`] carries digits the
    /// text form does not print. The two surfaces then publish different numbers for one
    /// score. The score here is a real one — the BM25 weight of `embedding space` over the
    /// MCP fixture corpus — chosen because a fraction with a small denominator is exact in
    /// both widths and would pass this test with the narrowing removed.
    ///
    /// Asserted as the *pair* agreeing rather than against a literal, so this stays a test of
    /// the property and not of whichever digits today's scorer happens to produce.
    #[test]
    fn a_score_reads_the_same_as_text_and_as_a_value() {
        let entry = Entry {
            node: "concept/embedding-space.yml".to_string(),
            origin: None,
            score: 2.588_180_3,
        };
        let as_text: serde_json::Value =
            serde_json::from_str(&serde_json::to_string(&entry).unwrap()).unwrap();
        let as_value = serde_json::to_value(&entry).unwrap();
        assert_eq!(
            as_text, as_value,
            "the CLI writes text and the MCP tool builds a value; they must agree"
        );
        // And the number is still the one that was computed, not a rounding of it.
        assert_eq!(as_value["score"].as_f64().unwrap() as f32, entry.score);
    }

    /// Degrading records the frozen reason AND its repair, together.
    ///
    /// The two are written into separate `&mut` bindings by a function whose other arm writes
    /// neither, which is the shape where one of them gets forgotten. A reason with no repair is
    /// a diagnosis with no treatment, and the states exist precisely because their treatments
    /// differ.
    #[test]
    fn degrading_records_the_reason_and_the_repair_and_falls_back() {
        let mut reason = None;
        let mut repair = None;
        let entries = degrade_or(
            Spanned::Degraded(
                crate::retrieval::STALE_CONTRACT,
                crate::retrieval::STALE_CONTRACT_REPAIR,
            ),
            &mut reason,
            &mut repair,
            || vec![(vec![], vec!["fell back".to_string()])],
        );
        assert_eq!(reason, Some("stale_contract"));
        assert_eq!(repair, Some(crate::retrieval::STALE_CONTRACT_REPAIR));
        assert_eq!(entries[0].1, vec!["fell back".to_string()]);
    }

    /// A step that found something reports no reason and does not run the fallback.
    #[test]
    fn finding_something_records_nothing_and_does_not_fall_back() {
        let mut reason = Some("stale-from-an-earlier-step");
        let mut repair = None;
        let entries = degrade_or(
            Spanned::Found(vec![(vec![], vec!["from the index".to_string()])]),
            &mut reason,
            &mut repair,
            || panic!("the fallback ran for a step that found its entries"),
        );
        assert_eq!(entries[0].1, vec!["from the index".to_string()]);
        // Untouched — a successful step does not clear a reason the caller already had, and
        // does not invent one.
        assert_eq!(reason, Some("stale-from-an-earlier-step"));
        assert_eq!(repair, None);
    }

    /// A remote index that did not answer reports its own reason, not the local one.
    ///
    /// The mapping is two lines and both arms look alike, which is exactly where a copied arm
    /// keeps the string it was copied from — and `stale_contract` would send a reader to
    /// rebuild an index that is not the problem.
    #[cfg(all(feature = "vector-read", feature = "s3-vectors"))]
    #[test]
    fn an_unreachable_remote_does_not_report_a_stale_contract() {
        let mut reason = None;
        let mut repair = None;
        degrade_or(
            Spanned::Degraded(
                crate::retrieval::REMOTE_UNAVAILABLE,
                crate::retrieval::REMOTE_UNAVAILABLE_REPAIR,
            ),
            &mut reason,
            &mut repair,
            Vec::new,
        );
        assert_eq!(reason, Some("remote_unavailable"));
        assert_ne!(reason, Some(crate::retrieval::STALE_CONTRACT));
        assert!(repair.is_some_and(|r| r.contains("index.remote")));
    }

    /// A model that would not load reports its own reason, and its repair names the cache.
    ///
    /// The third arm of the same two-line mapping, held for the same reason: `stale_contract`
    /// here would send a reader to rebuild an index whose only fault is a missing download.
    #[cfg(feature = "vector-read")]
    #[test]
    fn an_unloadable_model_does_not_report_a_stale_contract() {
        let mut reason = None;
        let mut repair = None;
        degrade_or(
            Spanned::Degraded(
                crate::retrieval::MODEL_UNAVAILABLE,
                crate::retrieval::MODEL_UNAVAILABLE_REPAIR,
            ),
            &mut reason,
            &mut repair,
            Vec::new,
        );
        assert_eq!(reason, Some("model_unavailable"));
        assert!(repair.is_some_and(|r| r.contains("model fetch")));
    }

    /// A backend, faithful in the three things [`search_index`] depends on: it asks the
    /// filter what it may apply, applies it, and applies the residual before returning —
    /// which is what both real backends do.
    ///
    /// `path_derived` is the answer the index gives about its own class metadata. It is a
    /// constructor argument and not a constant because both answers are behaviour under test.
    struct Backend {
        rows: Vec<crate::retrieval::Hit>,
        path_derived: bool,
        seen: std::cell::RefCell<Vec<crate::retrieval::Filter>>,
    }

    impl Backend {
        fn new(path_derived: bool, rows: Vec<crate::retrieval::Hit>) -> Self {
            Self {
                rows,
                path_derived,
                seen: std::cell::RefCell::new(Vec::new()),
            }
        }

        fn search(
            &self,
            filter: &crate::retrieval::Filter,
            residual: &dyn Fn(&crate::retrieval::Hit) -> bool,
        ) -> Result<crate::retrieval::Searched, String> {
            let applied = filter.as_applied(self.path_derived);
            self.seen.borrow_mut().push(applied.clone());
            let mut hits: Vec<crate::retrieval::Hit> = self
                .rows
                .iter()
                .filter(|r| applied.admits(&r.class))
                .filter(|r| residual(r))
                .cloned()
                .collect();
            // `s3vectors::response::finish`'s ordering, which both real backends return in:
            // score descending, ties broken on the path.
            hits.sort_by(|a, b| {
                b.score
                    .total_cmp(&a.score)
                    .then_with(|| a.path.cmp(&b.path))
            });
            Ok(crate::retrieval::Searched::Hits(hits))
        }

        fn applied(&self) -> Vec<crate::retrieval::Filter> {
            self.seen.borrow().clone()
        }
    }

    /// One indexed row: the path the index recorded, and the class it recorded for it.
    ///
    /// The two are separate arguments precisely because the premise under test is that they
    /// agree. A helper deriving one from the other could not express a stale index.
    fn row(path: &str, class: &str, score: f32) -> crate::retrieval::Hit {
        crate::retrieval::Hit {
            path: path.to_string(),
            class: class.to_string(),
            label: String::new(),
            passage: 0,
            text: String::new(),
            score,
            truncated: false,
            corpus: None,
            properties: None,
            origin: None,
        }
    }

    fn entries_of(backend: &Backend, classes: &[&str], nodes: &[Node]) -> Vec<String> {
        let classes: Vec<String> = classes.iter().map(|c| c.to_string()).collect();
        let anchored = search_index(
            |filter, residual| backend.search(filter, residual),
            &local(nodes, &classes),
        )
        .unwrap();
        match anchored {
            Anchored::Found((entries, _)) => entries.into_iter().map(|e| e.node).collect(),
            Anchored::Degraded(why, _) => panic!("degraded: {why}"),
        }
    }

    /// An index that vouches for its class metadata is handed the step's class set.
    ///
    /// This is the change RFC-0033 §4.5 deferred: the narrowing used to happen after the
    /// fetch, and `Filter::any()` was all a service ever saw.
    #[test]
    fn an_anchored_step_pushes_its_class_set_to_an_index_that_vouches_for_it() {
        let dir = fixture();
        let nodes = nodes(dir.path());
        let backend = Backend::new(
            true,
            vec![
                row(".yidam/corpus/gage/outlet.yml", "gage", 0.9),
                row(".yidam/corpus/reach/tailwater.yml", "reach", 0.8),
            ],
        );

        assert_eq!(
            entries_of(&backend, &["reach"], &nodes),
            ["reach/tailwater.yml"]
        );
        assert_eq!(
            backend.applied(),
            vec![crate::retrieval::Filter::nodes_of(&["reach".to_string()])],
            "the class set was not pushed"
        );
    }

    /// An index that makes no claim about its class metadata is searched wide, and the
    /// narrowing happens where it always did.
    ///
    /// The rows here are what an older binary's derivation could have written — the right
    /// nodes under a name this corpus does not use. Pushed, they would be excluded and the
    /// step would resolve to nothing; unpushed, the residual finds them by path.
    #[test]
    fn an_index_that_cannot_vouch_is_searched_wide_and_still_answers() {
        let dir = fixture();
        let nodes = nodes(dir.path());
        let backend = Backend::new(
            false,
            vec![
                row(".yidam/corpus/reach/tailwater.yml", "Reach", 0.9),
                row(".yidam/corpus/reach/canyon.yml", "Reach", 0.8),
                row(".yidam/corpus/gage/outlet.yml", "Gage", 0.7),
            ],
        );

        assert_eq!(
            entries_of(&backend, &["reach"], &nodes),
            ["reach/tailwater.yml", "reach/canyon.yml"],
            "a class derivation this binary does not share turned into an empty result"
        );
        assert_eq!(
            backend.applied(),
            vec![crate::retrieval::Filter::any()],
            "a filter naming nodes was pushed to an index that vouches for nothing"
        );
    }

    /// A step that narrowed to no class pushes nothing: `$in: []` is a validation error at the
    /// service, and there is no candidate node for it to have matched either way.
    #[test]
    fn an_empty_class_set_is_not_pushed() {
        let dir = fixture();
        let nodes = nodes(dir.path());
        let backend = Backend::new(
            true,
            vec![row(".yidam/corpus/reach/tailwater.yml", "reach", 0.9)],
        );

        assert!(entries_of(&backend, &[], &nodes).is_empty());
        assert_eq!(backend.applied(), vec![crate::retrieval::Filter::any()]);
    }

    /// This repository's corpus, as a local query hands it to [`resolve`].
    fn local<'a>(nodes: &'a [Node], classes: &'a [String]) -> Corpus<'a> {
        Corpus {
            origin: None,
            nodes,
            corpus_dir: ".yidam/corpus",
            classes,
        }
    }

    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let corpus = dir.path().join(".yidam/corpus");
        std::fs::create_dir_all(corpus.join("reach")).unwrap();
        std::fs::create_dir_all(corpus.join("gage")).unwrap();
        std::fs::write(
            corpus.join("reach/tailwater.yml"),
            "class: reach\nlabel: Tailwater\ndescription: Flow below the outlet works.\n",
        )
        .unwrap();
        std::fs::write(
            corpus.join("reach/canyon.yml"),
            "class: reach\nlabel: Canyon\ndescription: An unregulated mountain reach.\n",
        )
        .unwrap();
        std::fs::write(
            corpus.join("gage/outlet.yml"),
            "class: gage\nlabel: Outlet works gage\ndescription: Below the outlet works.\n",
        )
        .unwrap();
        dir
    }

    fn nodes(dir: &std::path::Path) -> Vec<Node> {
        let corpus = dir.join(".yidam/corpus");
        crate::corpus::load_nodes(dir, &walk_corpus_instances(&corpus), &Overlay::default())
    }

    fn resolved(query: &str, classes: &[&str], k: usize) -> Resolved {
        let dir = fixture();
        let nodes = nodes(dir.path());
        let classes: Vec<String> = classes.iter().map(|c| c.to_string()).collect();
        resolve(&Retrieval::NoIndex, 0, query, k, &[local(&nodes, &classes)]).unwrap()
    }

    /// The class is a filter on candidates, not a check after the fact. `gage/outlet` is the
    /// better keyword match for "outlet works" and must not appear at all.
    #[test]
    fn the_anchor_never_leaves_the_class_it_names() {
        let r = resolved("outlet works", &["reach"], 5);
        assert!(
            r.corpora[0].entries.iter().all(|e| e.starts_with("reach/")),
            "{:?}",
            r.corpora[0].entries
        );
    }

    /// `--anchor-k` is a width, and an anchor is a starting point rather than an answer.
    #[test]
    fn k_bounds_the_entry_set() {
        let r = resolved("outlet works below", &["reach"], 1);
        assert_eq!(r.corpora[0].entries.len(), 1);
        assert_eq!(r.corpora[0].entries[0], "reach/tailwater.yml");
    }

    /// The degraded arm reports why and what to do, from `Retrieval` and not from a second
    /// list here — the whole reason that type moved out of `cmd/serve`.
    #[test]
    fn a_degraded_anchor_says_why_and_what_to_do() {
        let r = resolved("outlet works", &["reach"], 5);
        assert!(r.anchor.degraded);
        assert_eq!(r.anchor.degraded_reason, Some("no_index"));
        assert!(r.anchor.repair.unwrap().contains("index build"));
    }

    /// A scan costs what a scan costs. The fallback reads every candidate to score it, and
    /// the cost block has to show that or `bench` would read a degraded anchor as a cheap one.
    ///
    /// The query is nonsense syllables on purpose: the shared scorer matches **substrings**,
    /// not words, so an ordinary-looking miss like "nothing matches this at all" scores every
    /// node in this fixture — `at` is inside `tailwater`. That is `retrieve`'s own behaviour
    /// and not a defect here, but it makes a "matches nothing" fixture harder to write than
    /// it looks, and the first draft of this test asserted the opposite of what it ran.
    #[test]
    fn the_fallback_charges_for_every_candidate_it_scored() {
        let r = resolved("zzzz qqqq", &["reach"], 5);
        assert!(r.corpora[0].entries.is_empty());
        assert_eq!(
            r.corpora[0].read.len(),
            2,
            "both reaches were read to reject them"
        );
    }

    /// An anchor that resolves to nothing is not an error and not a rejection — it is an
    /// empty answer that still says which path produced it.
    #[test]
    fn an_anchor_that_matches_nothing_still_reports_its_path() {
        let r = resolved("zzzz qqqq", &["reach"], 5);
        assert!(r.anchor.entries.is_empty());
        assert_eq!(r.anchor.degraded_reason, Some("no_index"));
    }

    /// A dependency `up` beside the local fixture, holding a reach of its own and a namesake
    /// of the local `reach/tailwater.yml` — the pair a resolver keyed by `class/name` alone
    /// would confuse.
    fn dependency(dir: &std::path::Path) -> Vec<Node> {
        let owner = dir.join(".yidam/tonpa/up");
        let corpus = owner.join("corpus");
        std::fs::create_dir_all(corpus.join("reach")).unwrap();
        std::fs::write(
            corpus.join("reach/far.yml"),
            "class: reach\nlabel: Far reach\ndescription: Flow below a distant outlet works.\n",
        )
        .unwrap();
        std::fs::write(
            corpus.join("reach/tailwater.yml"),
            "class: reach\nlabel: Their tailwater\ndescription: Another corpus's reach.\n",
        )
        .unwrap();
        crate::corpus::load_nodes(&owner, &walk_corpus_instances(&corpus), &Overlay::default())
    }

    fn up<'a>(nodes: &'a [Node], classes: &'a [String]) -> Corpus<'a> {
        Corpus {
            origin: Some("up"),
            nodes,
            corpus_dir: "corpus",
            classes,
        }
    }

    /// A dependency's row, as the local index holds it (#2333).
    fn dep_row(id: &str, class: &str, score: f32) -> crate::retrieval::Hit {
        crate::retrieval::Hit {
            origin: Some("up".to_string()),
            ..row(&format!(".yidam/tonpa/up/corpus/{id}"), class, score)
        }
    }

    fn found(anchored: Anchored) -> Vec<String> {
        match anchored {
            Anchored::Found((entries, _)) => entries.into_iter().map(|e| e.node).collect(),
            Anchored::Degraded(why, _) => panic!("degraded: {why}"),
        }
    }

    /// #2348: each corpus is entered through its own rows, and only through them.
    ///
    /// The index ranks the dependency's namesake of a local node first. The local corpus must
    /// not enter through it — the row names `up` — and the dependency must enter through it
    /// and its own other reach, never through the local rows that outrank the second.
    #[test]
    fn each_corpus_is_entered_through_its_own_rows() {
        let dir = fixture();
        let ours = nodes(dir.path());
        let theirs = dependency(dir.path());
        let classes = vec!["reach".to_string()];
        let backend = Backend::new(
            true,
            vec![
                dep_row("reach/tailwater.yml", "reach", 0.95),
                row(".yidam/corpus/reach/canyon.yml", "reach", 0.9),
                row(".yidam/corpus/reach/tailwater.yml", "reach", 0.85),
                dep_row("reach/far.yml", "reach", 0.5),
            ],
        );
        let search = |corpus: &Corpus| {
            search_index(|filter, residual| backend.search(filter, residual), corpus).unwrap()
        };

        assert_eq!(
            found(search(&local(&ours, &classes))),
            ["reach/canyon.yml", "reach/tailwater.yml"],
            "the local corpus entered through a dependency's row"
        );
        assert_eq!(
            found(search(&up(&theirs, &classes))),
            ["reach/tailwater.yml", "reach/far.yml"],
            "the dependency was not entered through its own rows alone"
        );
    }

    /// The report names each entry's corpus, qualifies a dependency's id the way `results`
    /// does, and says `k` counted per corpus — so a `k` of 1 opens on one entry in each.
    #[test]
    fn a_spanning_anchor_reports_whose_each_entry_is_and_counts_k_per_corpus() {
        let dir = fixture();
        let ours = nodes(dir.path());
        let theirs = dependency(dir.path());
        let classes = vec!["reach".to_string()];
        let r = resolve(
            &Retrieval::NoIndex,
            0,
            "outlet works",
            1,
            &[local(&ours, &classes), up(&theirs, &classes)],
        )
        .unwrap();

        assert_eq!((r.anchor.k, r.anchor.k_per), (1, "corpus"));
        let entries: Vec<(&str, Option<&str>)> = r
            .anchor
            .entries
            .iter()
            .map(|e| (e.node.as_str(), e.origin.as_deref()))
            .collect();
        assert_eq!(
            entries,
            [
                ("reach/tailwater.yml", None),
                ("up::reach/far.yml", Some("up")),
            ]
        );
        // The walk gets each corpus's own, unqualified: they are ids in the corpus it runs over.
        assert_eq!(r.corpora[0].entries, ["reach/tailwater.yml"]);
        assert_eq!(r.corpora[1].entries, ["reach/far.yml"]);
    }

    /// A degraded spanning anchor is keyword search in every corpus, each over its own
    /// candidates, and one `degraded` flag says so of all of them.
    #[test]
    fn a_degraded_spanning_anchor_scores_each_corpus_by_keyword_and_says_so_once() {
        let dir = fixture();
        let ours = nodes(dir.path());
        let theirs = dependency(dir.path());
        let classes = vec!["reach".to_string()];
        let r = resolve(
            &Retrieval::NoIndex,
            0,
            "outlet works",
            5,
            &[local(&ours, &classes), up(&theirs, &classes)],
        )
        .unwrap();

        assert!(r.anchor.degraded);
        assert_eq!(r.anchor.degraded_reason, Some("no_index"));
        // Each corpus read its own two reaches to score them, and no other corpus's.
        assert_eq!(r.corpora[0].read.len(), 2);
        assert_eq!(
            r.corpora[1].read,
            ["reach/far.yml", "reach/tailwater.yml"],
            "{:?}",
            r.corpora[1].read
        );
    }

    /// No index is the keyword fallback, and it spans: nothing to refuse.
    #[test]
    fn a_missing_index_is_not_refused_for_spanning() {
        let dir = fixture();
        let ours = nodes(dir.path());
        let theirs = dependency(dir.path());
        let classes = vec!["reach".to_string()];
        assert_eq!(
            unspannable(
                &Retrieval::NoIndex,
                &[local(&ours, &classes), up(&theirs, &classes)]
            ),
            None
        );
    }

    /// A local index with no row for a dependency the step could enter is refused, naming
    /// the package and the build that writes its rows; one holding its rows is not.
    #[cfg(feature = "vector-read")]
    #[test]
    fn a_dependency_the_index_holds_no_rows_for_is_named() {
        let dir = fixture();
        let ours = nodes(dir.path());
        let theirs = dependency(dir.path());
        let classes = vec!["reach".to_string()];
        let corpora = [local(&ours, &classes), up(&theirs, &classes)];
        let index = |origin: Option<&str>| {
            Retrieval::Vector(Box::new(crate::retrieval::vector::IndexState {
                rows: vec![crate::model::VectorRow {
                    path: ".yidam/corpus/reach/canyon.yml".to_string(),
                    class: "reach".to_string(),
                    label: String::new(),
                    passage: 0,
                    text: String::new(),
                    vector: vec![1.0],
                    properties: None,
                    origin: origin.map(str::to_string),
                }],
                model_id: "m".to_string(),
                embed_config: None,
                embedder: std::cell::RefCell::new(None),
                space: std::cell::RefCell::new(None),
                properties_indexed: false,
                runtime: crate::embedding::Runtime::default(),
            }))
        };

        let refused = unspannable(&index(None), &corpora).expect("refused");
        assert!(refused.contains("`up`"), "{refused}");
        assert!(refused.contains("merge_imported_index"), "{refused}");
        assert_eq!(unspannable(&index(Some("up")), &corpora), None);
        // And a dependency with nothing of the step's class has nothing to enter: not refused.
        let none = vec!["gage".to_string()];
        assert_eq!(
            unspannable(&index(None), &[local(&ours, &none), up(&theirs, &none)]),
            None
        );
    }
}
