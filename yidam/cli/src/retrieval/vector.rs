//! The vector path — the only part of yidam that needs the ML stack.
//!
//! It lives in its own module so the light build never *names* `fastembed`. That is the
//! whole reason the file exists: `serve` used to be gated wholesale on the `index` feature
//! because [`IndexState`] held a `TextEmbedding`, so the one command that makes a corpus
//! reachable by an agent was in the build almost nobody installs. Everything else the server
//! does — reading a node, walking edges, listing a class, answering open questions, and now
//! executing a typed query — was never index-dependent and is compiled unconditionally.
//!
//! [`search`] returns *scores*, not a response. It used to return the MCP `retrieve` body,
//! which put half the `degraded` convention — the present-and-null half — inside the one
//! module the degradable build does not compile. Shaping happens at each call site now, so
//! both branches of that convention live where both are reachable.

use std::sync::Mutex;

use crate::model::VectorRow;
use crate::retrieval::{Hit, Searched};

pub(crate) struct IndexState {
    pub rows: Vec<VectorRow>,
    pub model_id: String,
    /// The index's reproducibility contract, carrying the witness [`search`] checks itself
    /// against. `None` for indexes built before the block existed — see [`Verdict::Unverifiable`].
    pub embed_config: Option<crate::embed_config::EmbedConfig>,
    /// Lazily initialised on the first search — loading model weights takes seconds and many
    /// sessions never search at all.
    ///
    /// Behind a lock, so two searches may be asked at once and embed one after the other
    /// (#2715). The first holds it while the model loads, and the rest wait for that load.
    pub embedder: Mutex<Option<fastembed::TextEmbedding>>,
    /// The witness verdict, computed once beside the embedder and reused after. Written only
    /// while [`Self::embedder`] is held.
    pub space: Mutex<Option<crate::embed_config::Verdict>>,
    /// Whether the index carries the `properties` column (#1029). An index built before the
    /// column existed decodes with every row's `properties` as `None`, which a `where` cannot
    /// tell from "no ordered property" — so the question is asked of the schema, once, and a
    /// `where` against an index without the column is rejected rather than answered empty.
    pub properties_indexed: bool,
    /// Where the query embedder finds its model — the corpus's cache (#1516).
    pub runtime: crate::embedding::Runtime,
}

/// The top `k` rows the filter admits, by cosine similarity, highest first.
///
/// `filter` is the pushable half of the question and `residual` the rest — see
/// [`crate::retrieval::Filter`]. A local scan can apply both without distinction, and does not:
/// keeping them separate here is what lets the two backends be held to one reading of a
/// filter, and what makes `retrieve`'s class test and an anchored step's ownership test
/// different kinds of thing in both.
pub(crate) fn search(
    index: &IndexState,
    query: &str,
    k: usize,
    filter: &crate::retrieval::Filter,
    residual: impl Fn(&Hit) -> bool,
) -> Result<Searched, String> {
    let mut embedder = super::held(&index.embedder);
    if embedder.is_none() {
        // The variant the index recorded, not whichever one the name resolves to (#1925).
        let recorded = index.embed_config.as_ref().map(|c| c.model_file.as_str());
        let (model, _, _) = crate::embedding::resolve_recorded(&index.model_id, recorded)
            .map_err(|e| format!("resolving embedding model: {e}"))?;
        // Not an `Err`: the caller has a keyword arm, and a model that would not download is
        // no reason to answer nothing (#1516). The embedder stays unset, so the next search
        // tries again — see `super::MODEL_UNAVAILABLE`.
        let mut loaded = match crate::embedding::load(model, &index.runtime) {
            Ok(loaded) => loaded,
            Err(e) => {
                return Ok(Searched::ModelUnavailable(format!(
                    "loading embedding model {}: {e:#}",
                    index.model_id
                )))
            }
        };

        // The witness, checked here and not by a command someone remembers to run.
        //
        // `yidam index verify` has always been able to answer this and has never been on
        // anyone's path: the query path embedded and scored without ever consulting the block
        // written for exactly this. So an upgrade that moved the vector space — fastembed 6
        // takes `ort` rc.13, whose ONNX Runtime is four versions newer and whose quantized
        // kernels answer differently — degraded rankings silently, with no error and no
        // warning (#536).
        //
        // One extra embed, on the path that has just paid seconds to load the model, and only
        // for the sessions that search at all. `runtime: None` is deliberate: `known_delta`
        // names runtimes that cannot load these weights, and this one just did.
        let verdict = match &index.embed_config {
            Some(config) => {
                let probe = loaded
                    .embed(
                        vec![crate::embed_config::VERIFICATION_PROBE.to_string()],
                        None,
                    )
                    .map_err(|e| format!("embedding the verification probe: {e}"))?
                    .remove(0);
                crate::embed_config::verify(config, &probe, None).verdict
            }
            // No contract to check against. Every index built before the block existed is
            // here, and failing closed would break all of them at once.
            None => crate::embed_config::Verdict::Unverifiable,
        };
        *super::held(&index.space) = Some(verdict);
        *embedder = Some(loaded);
    }

    if matches!(
        super::held(&index.space).as_ref(),
        Some(crate::embed_config::Verdict::Mismatch)
    ) {
        return Ok(Searched::SpaceMismatch);
    }
    let query_vec = embedder
        .as_mut()
        .ok_or("the embedder was initialised above and is missing")?
        .embed(vec![query.to_string()], None)
        .map_err(|e| format!("embedding query: {e}"))?
        .remove(0);

    // What this index will actually apply. A filter naming *nodes* is a claim about a
    // derivation the index has to vouch for — see `crate::retrieval::Filter::as_applied`.
    // A local scan pays nothing for the wider read, so a "no" only ever costs a remote index
    // a round trip; it is asked here anyway, because one reading of a filter across both
    // backends is what stops them disagreeing about what one means.
    let filter = filter.as_applied(
        index
            .embed_config
            .as_ref()
            .is_some_and(|c| c.classes_are_path_derived()),
    );

    // Index vectors are L2-normalized (see embed.config.json), so cosine
    // similarity reduces to the dot product.
    let hits: Vec<Hit> = index
        .rows
        .iter()
        .filter(|r| filter.admits(&r.class))
        .map(|r| Hit {
            path: r.path.clone(),
            class: r.class.clone(),
            label: r.label.clone(),
            passage: r.passage,
            text: r.text.clone(),
            score: r.vector.iter().zip(&query_vec).map(|(a, b)| a * b).sum(),
            // Not a placeholder. A local index carries whole text — there is no per-row
            // ceiling in `.yidam/index/` to cut against — so this backend answers `false`
            // about every row it will ever hold.
            truncated: false,
            // Nor is this one. A local index is built by this repository, so no row in it
            // came out of a shared *bucket* — which is what `None` says. Spanning corpora
            // that way is a property of the remote backend, and this one has none to share.
            corpus: None,
            properties: r.properties.clone(),
            // What a local index *can* hold since #2333: the rows of a dependency installed
            // under `.yidam/tonpa/`, each naming the package it came from.
            origin: r.origin.clone(),
        })
        .collect();

    // Ordered and cut by the same function the remote backend uses. Ties break on the path,
    // not on index order: two rows at the same score must come back in the same order on every
    // run, or a golden that pins an entry node is pinning the Arrow file's row layout.
    Ok(Searched::Hits(crate::s3vectors::response::finish(
        hits, residual, k,
    )))
}
