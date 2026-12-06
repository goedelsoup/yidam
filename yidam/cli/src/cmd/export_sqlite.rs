use anyhow::{Context, Result};
use rusqlite::Connection;
use std::path::Path;

use crate::model::{index_rows, DomainModel};

/// Register the sqlite-vec extension for every connection this process opens.
/// Safe to call repeatedly; `sqlite3_auto_extension` deduplicates.
///
/// **The crate's one `unsafe`,** and `[lints.rust] unsafe_code = "deny"` in `Cargo.toml` is
/// written as `deny` rather than `forbid` so that this exception can exist and be seen.
///
/// It cannot be written safely: `sqlite3_auto_extension` takes a C function pointer and
/// hands it to SQLite to call on every connection this process opens. What makes it sound is
/// that the pointer is sqlite-vec's own init function, whose signature is checked against
/// `rusqlite::ffi`'s declaration by the `type InitFn` alias below — a mismatch is a compile
/// error rather than a call through a wrong signature.
#[allow(unsafe_code)]
fn register_sqlite_vec() {
    unsafe {
        type InitFn = unsafe extern "C" fn(
            *mut rusqlite::ffi::sqlite3,
            *mut *mut std::os::raw::c_char,
            *const rusqlite::ffi::sqlite3_api_routines,
        ) -> std::os::raw::c_int;
        let init: InitFn =
            std::mem::transmute(sqlite_vec::sqlite3_vec_init as *const std::os::raw::c_void);
        rusqlite::ffi::sqlite3_auto_extension(Some(init));
    }
}

fn f32s_to_blob(vector: &[f32]) -> Vec<u8> {
    vector.iter().flat_map(|f| f.to_le_bytes()).collect()
}

/// Write the vector index as a single-file SQLite database using the
/// `sqlite-vec` extension: a `corpus_vec` vec0 virtual table with the
/// embeddings plus metadata columns, one row per passage, and a `corpus_meta` table carrying the
/// embedding contract so consumers embed queries with matching settings.
///
/// Vectors come from the already-built Arrow index — nothing is re-embedded.
/// The embedding dimension is read from `embed.config.json` (falling back to
/// `meta.json` for pre-contract indexes), never hardcoded.
pub(crate) fn render_sqlite(model: &DomainModel, out: &Path) -> Result<()> {
    let index = model.index.as_ref().context(
        "no vector index — run `yidam embed && yidam index-build` before exporting sqlite",
    )?;
    let rows = index_rows(index)?;

    let (model_id, dim, pooling, normalize) = match &index.embed_config {
        Some(ec) => (
            ec.model_id.clone(),
            ec.embedding_dim as i64,
            Some(ec.pooling.clone()),
            Some(ec.normalize),
        ),
        // Pre-contract index: meta.json knows the model and dim, but the
        // pooling/normalize settings were never pinned — stored as NULL
        // rather than guessed.
        None => (
            index.meta["model_name"]
                .as_str()
                .unwrap_or("unknown")
                .to_string(),
            index.meta["embedding_dim"].as_i64().unwrap_or(0),
            None,
            None,
        ),
    };
    anyhow::ensure!(
        dim > 0,
        "embedding dimension unknown — rebuild with `yidam index-build`"
    );

    register_sqlite_vec();
    if out.exists() {
        std::fs::remove_file(out)
            .with_context(|| format!("removing existing {}", out.display()))?;
    }
    let conn = Connection::open(out)?;

    conn.execute_batch(&format!(
        "CREATE VIRTUAL TABLE corpus_vec USING vec0(
           path TEXT,
           class TEXT,
           label TEXT,
           +passage INTEGER,
           +text TEXT,
           +properties TEXT,
           embedding FLOAT[{dim}]
         );
         CREATE TABLE corpus_meta (
           model_id TEXT,
           embedding_dim INTEGER,
           pooling TEXT,
           normalize INTEGER,
           indexed_commit TEXT,
           generated_at INTEGER
         );"
    ))?;

    conn.execute(
        "INSERT INTO corpus_meta (model_id, embedding_dim, pooling, normalize, indexed_commit, generated_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        rusqlite::params![
            model_id,
            dim,
            pooling,
            normalize,
            index.meta["indexed_commit"].as_str(),
            model.provenance.generated_at as i64,
        ],
    )?;

    let mut insert = conn.prepare(
        "INSERT INTO corpus_vec (path, class, label, passage, text, properties, embedding)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )?;
    for row in &rows {
        anyhow::ensure!(
            row.vector.len() as i64 == dim,
            "vector for {} has {} dims, expected {dim}",
            row.path,
            row.vector.len()
        );
        insert.execute(rusqlite::params![
            row.path,
            row.class,
            row.label,
            // One row per passage, so a long node is several rows under one `path` (RFC-0060).
            // A `vec0` query returns rows; a reader wanting nodes groups by `path`.
            row.passage,
            row.text,
            // Null where the index carried none — an older index, or a node with no ordered
            // property — which is the same answer the Arrow column gives (#1029).
            row.properties,
            f32s_to_blob(&row.vector),
        ])?;
    }
    drop(insert);
    conn.close().map_err(|(_, e)| e)?;

    println!(
        "SQLite vector DB written: {} row(s), {dim} dims, model {model_id} → {}",
        rows.len(),
        out.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::embed_config::EmbedConfig;
    use crate::model::{IndexData, RenderedViews};
    use arrow_array::{FixedSizeListArray, Float32Array, RecordBatch, StringArray, UInt32Array};
    use arrow_schema::{DataType, Field, Schema};
    use std::sync::Arc;

    /// Build Arrow IPC bytes the way `index_build` does.
    fn arrow_ipc(rows: &[(&str, &str, &str, &str, Vec<f32>)], dim: i32) -> Vec<u8> {
        let schema = Arc::new(Schema::new(vec![
            Field::new("path", DataType::Utf8, false),
            Field::new("class", DataType::Utf8, false),
            Field::new("label", DataType::Utf8, false),
            Field::new("passage", DataType::UInt32, false),
            Field::new("text", DataType::Utf8, false),
            Field::new("properties", DataType::Utf8, true),
            Field::new(
                "vector",
                DataType::FixedSizeList(Arc::new(Field::new("item", DataType::Float32, true)), dim),
                false,
            ),
        ]));
        let flat: Float32Array = rows
            .iter()
            .flat_map(|r| r.4.iter().copied())
            .collect::<Vec<f32>>()
            .into();
        let vectors = FixedSizeListArray::new(
            Arc::new(Field::new("item", DataType::Float32, true)),
            dim,
            Arc::new(flat),
            None,
        );
        let batch = RecordBatch::try_new(
            schema.clone(),
            vec![
                Arc::new(rows.iter().map(|r| Some(r.0)).collect::<StringArray>()),
                Arc::new(rows.iter().map(|r| Some(r.1)).collect::<StringArray>()),
                Arc::new(rows.iter().map(|r| Some(r.2)).collect::<StringArray>()),
                // Numbered within each path from zero, as `index_build` numbers passages.
                Arc::new(
                    rows.iter()
                        .enumerate()
                        .map(|(i, r)| rows[..i].iter().filter(|p| p.0 == r.0).count() as u32)
                        .collect::<UInt32Array>(),
                ),
                Arc::new(rows.iter().map(|r| Some(r.3)).collect::<StringArray>()),
                // One row in three carries an ordered property, the way a corpus does.
                Arc::new(
                    rows.iter()
                        .enumerate()
                        .map(|(i, _)| (i == 0).then_some(r#"{"began":"1893"}"#))
                        .collect::<StringArray>(),
                ),
                Arc::new(vectors),
            ],
        )
        .unwrap();
        let mut bytes = Vec::new();
        {
            let mut writer = arrow_ipc::writer::FileWriter::try_new(&mut bytes, &schema).unwrap();
            writer.write(&batch).unwrap();
            writer.finish().unwrap();
        }
        bytes
    }

    fn test_model(dim: i32) -> DomainModel {
        // Unit vectors along different axes: cosine top-1 is unambiguous.
        let mut alpha = vec![0.0f32; dim as usize];
        alpha[0] = 1.0;
        let mut gamma = vec![0.0f32; dim as usize];
        gamma[1] = 1.0;
        model_of(
            &[
                (
                    ".yidam/corpus/concept/alpha.yml",
                    "concept",
                    "Alpha",
                    "alpha text",
                    alpha,
                ),
                (
                    ".yidam/corpus/concept/gamma.yml",
                    "concept",
                    "Gamma",
                    "gamma text",
                    gamma,
                ),
            ],
            dim,
        )
    }

    fn model_of(rows: &[(&str, &str, &str, &str, Vec<f32>)], dim: i32) -> DomainModel {
        let ipc = arrow_ipc(rows, dim);
        DomainModel {
            classes: vec![],
            instances: vec![],
            skills: vec![],
            decisions: vec![],
            roles: Vec::new(),
            index: Some(IndexData {
                arrow_ipc: ipc,
                tonpa_ipc: None,
                meta_raw: b"{}".to_vec(),
                meta: serde_json::json!({"indexed_commit": "abc1234"}),
                source: crate::index_source::IndexSource::Local,
                dir: std::path::PathBuf::new(),
                embed_config: Some(EmbedConfig::for_fastembed_model(
                    "Xenova/all-MiniLM-L6-v2",
                    dim,
                    "onnx/model_quantized.onnx",
                    "AllMiniLML6V2Q",
                )),
            }),
            provenance: crate::model::test_provenance(),
            rendered: RenderedViews {
                corpus_index: String::new(),
                graph_check: String::new(),
                decisions_log: String::new(),
                skills_index: String::new(),
            },
        }
    }

    #[test]
    fn meta_table_matches_embed_config() {
        let tmp = tempfile::TempDir::new().unwrap();
        let db = tmp.path().join("corpus.db");
        render_sqlite(&test_model(4), &db).unwrap();

        let conn = Connection::open(&db).unwrap();
        let (model_id, dim, pooling, normalize): (String, i64, String, i64) = conn
            .query_row(
                "SELECT model_id, embedding_dim, pooling, normalize FROM corpus_meta",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(model_id, "Xenova/all-MiniLM-L6-v2");
        assert_eq!(dim, 4);
        assert_eq!(pooling, "mean");
        assert_eq!(normalize, 1);
    }

    #[test]
    fn vec0_ann_query_returns_correct_top1() {
        let tmp = tempfile::TempDir::new().unwrap();
        let db = tmp.path().join("corpus.db");
        render_sqlite(&test_model(4), &db).unwrap();

        let conn = Connection::open(&db).unwrap();
        // Query near the gamma axis: gamma must rank first.
        let query = f32s_to_blob(&[0.1, 0.99, 0.0, 0.0]);
        let (label, path): (String, String) = conn
            .query_row(
                "SELECT label, path FROM corpus_vec WHERE embedding MATCH ?1 \
                 ORDER BY distance LIMIT 1",
                [query],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(label, "Gamma");
        assert_eq!(path, ".yidam/corpus/concept/gamma.yml");
    }

    /// A long node is several rows under one path, and the documented query groups them.
    ///
    /// The query here is the one `docs/domain-computer.md` gives: over-fetch rows, then keep
    /// each path's nearest. Without the grouping a node of many passages fills the top `k`.
    #[test]
    fn a_long_node_is_one_answer_when_grouped_by_path() {
        let gamma = ".yidam/corpus/concept/gamma.yml";
        let m = model_of(
            &[
                (gamma, "concept", "Gamma", "first", vec![0.0, 1.0, 0.0, 0.0]),
                (
                    gamma,
                    "concept",
                    "Gamma",
                    "second",
                    vec![0.2, 0.98, 0.0, 0.0],
                ),
                (
                    ".yidam/corpus/concept/alpha.yml",
                    "concept",
                    "Alpha",
                    "alpha text",
                    vec![1.0, 0.0, 0.0, 0.0],
                ),
            ],
            4,
        );
        let tmp = tempfile::TempDir::new().unwrap();
        let db = tmp.path().join("corpus.db");
        render_sqlite(&m, &db).unwrap();

        let conn = Connection::open(&db).unwrap();
        let query = f32s_to_blob(&[0.1, 0.99, 0.0, 0.0]);
        let rows: i64 = conn
            .query_row("SELECT count(*) FROM corpus_vec", [], |r| r.get(0))
            .unwrap();
        assert_eq!(rows, 3, "one row per passage");
        let mut grouped = conn
            .prepare(
                "WITH knn AS MATERIALIZED \
                   (SELECT path, distance FROM corpus_vec WHERE embedding MATCH ?1 AND k = 40) \
                 SELECT path, min(distance) AS d FROM knn GROUP BY path ORDER BY d LIMIT 5",
            )
            .unwrap();
        let paths: Vec<String> = grouped
            .query_map([query], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(paths.len(), 2, "{paths:?}");
        assert_eq!(paths[0], ".yidam/corpus/concept/gamma.yml");
        let passages: Vec<i64> = conn
            .prepare("SELECT passage FROM corpus_vec WHERE path = ?1 ORDER BY passage")
            .unwrap()
            .query_map([&paths[0]], |r| r.get(0))
            .unwrap()
            .map(Result::unwrap)
            .collect();
        assert_eq!(passages, vec![0, 1]);
    }

    #[test]
    fn export_without_index_is_a_clear_error() {
        let mut m = test_model(4);
        m.index = None;
        let tmp = tempfile::TempDir::new().unwrap();
        let err = render_sqlite(&m, &tmp.path().join("corpus.db")).unwrap_err();
        assert!(err.to_string().contains("index-build"));
    }

    #[test]
    fn re_export_overwrites_cleanly() {
        let tmp = tempfile::TempDir::new().unwrap();
        let db = tmp.path().join("corpus.db");
        render_sqlite(&test_model(4), &db).unwrap();
        render_sqlite(&test_model(4), &db).unwrap();

        let conn = Connection::open(&db).unwrap();
        let count: i64 = conn
            .query_row("SELECT count(*) FROM corpus_vec", [], |r| r.get(0))
            .unwrap();
        assert_eq!(count, 2);
    }
}
