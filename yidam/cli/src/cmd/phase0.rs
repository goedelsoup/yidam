//! THROWAWAY — phase 0 of RFC-0098 (#2638). Not for merging.
//!
//! Arm A's row selection, outside the browser: what `askQuestion` in `assets/web/main.js`
//! does before it prompts. Every index row is scored by cosine against the question and the
//! top `k` are kept, with no grouping by node and no keyword arm. A tie keeps index order,
//! as JavaScript's stable sort does.

use anyhow::{anyhow, bail, Result};

/// The top `k` index rows for each question, as `askQuestion` would select them.
pub fn phase0_rows(
    root: &std::path::Path,
    questions: &[String],
    k: usize,
) -> Result<serde_json::Value> {
    let state = crate::cmd::serve::ServerState::load(root)?;
    let crate::cmd::serve::Retrieval::Vector(index) = &state.retrieval else {
        bail!("this corpus has no local vector index — arm A has nothing to score");
    };
    let recorded = index.embed_config.as_ref().map(|c| c.model_file.as_str());
    let (model, _, _) = crate::embedding::resolve_recorded(&index.model_id, recorded)?;
    let mut embedder = crate::embedding::load(model, &index.runtime)?;
    let vectors = embedder
        .embed(questions.to_vec(), None)
        .map_err(|e| anyhow!("embedding the questions: {e}"))?;
    let mut out = Vec::new();
    for (question, qv) in questions.iter().zip(vectors) {
        let mut scored: Vec<(f32, &crate::model::VectorRow)> = index
            .rows
            .iter()
            .map(|r| (r.vector.iter().zip(&qv).map(|(a, b)| a * b).sum(), r))
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        let rows: Vec<serde_json::Value> = scored
            .into_iter()
            .take(k)
            .map(|(score, r)| {
                serde_json::json!({
                    "path": r.path, "class": r.class, "label": r.label,
                    "passage": r.passage, "text": r.text, "score": score,
                })
            })
            .collect();
        out.push(serde_json::json!({ "question": question, "rows": rows }));
    }
    Ok(
        serde_json::json!({ "model": index.model_id, "rows_in_index": index.rows.len(), "asked": out }),
    )
}
