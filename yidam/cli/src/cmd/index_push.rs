//! `yidam index push` — make a vector bucket's index equal to `.yidam/index/`.
//!
//! # A mirror, not an append
//!
//! The push writes every local row and then deletes the keys under this corpus's prefix that
//! the local index no longer has. That second half is the whole difference between this and an
//! uploader, and it is the failure #807/#808 recorded in another part of this repository: a
//! writer that only adds leaves entries nothing can see, and a node deleted from the corpus
//! goes on being findable indefinitely.
//!
//! What it never deletes is anything that is not this corpus's — the witness record, and
//! another corpus's vectors once an index holds more than one. [`crate::s3vectors::ops::plan_mirror`]
//! owns that rule and asserts it.
//!
//! # What it needs, and what it does not
//!
//! `vector-read`, because it decodes `index/corpus.arrow`. That is also the build that makes
//! one (#1287), but the machine that pushes is still not necessarily the machine that built:
//! an index pulled from a vault can be pushed as it stands.
//!
//! It does not embed anything, so it never loads a model. See
//! [`crate::s3vectors::request::witness`] for what that costs and why it is the right trade.

use anyhow::{bail, Context, Result};

use crate::config::Config;
use crate::model::{index_rows, load_domain_model};
use crate::s3vectors::{
    ops::{self, MirrorPlan, Session},
    request::{self, OutVector},
    transport::Client,
    RemoteIndex,
};
use crate::vault::creds;

pub fn index_push(root: Option<&std::path::Path>, dry_run: bool, create: bool) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    // First, and on `--dry-run` too: a rehearsal of a push that would be refused is refused.
    crate::publish::clear(
        &root,
        "push the vector index to the bucket `[index.remote]` declares",
        "index",
        crate::vault::derived_sources(crate::vault::Derived::Index),
    )?;

    let config = Config::at(&root);
    let cfg = config.strict()?;
    let declared = cfg.index.remote.as_ref().ok_or_else(|| {
        anyhow::anyhow!(
            "this corpus declares no remote index.\n  \
             Add one to .yidam/config.toml:\n\n  \
             [index.remote]\n  \
             kind   = \"s3-vectors\"\n  \
             bucket = \"<vector bucket>\"\n  \
             index  = \"<vector index>\"\n  \
             region = \"<aws region>\""
        )
    })?;
    let remote = RemoteIndex::resolve(declared)?;

    let model = load_domain_model(&root)?.local_index_only();
    let index = model.index.as_ref().ok_or_else(|| {
        anyhow::anyhow!(
            "this corpus has no index to push.\n  \
             Run `yidam embed && yidam index build` first."
        )
    })?;

    // The contract travels with the vectors or the push is sending rows nothing can verify.
    let contract = index.embed_config.as_ref().ok_or_else(|| {
        anyhow::anyhow!(
            "this index carries no {} — it was built before the embedding contract existed.\n  \
             Rebuild it with `yidam index build`: pushing it would put rows in a vector bucket \
             that no reader can check its own embedder against.",
            crate::embed_config::EMBED_CONFIG_FILENAME
        )
    })?;

    // **A push cannot proceed without the genesis hash**, and refusing is not pedantry.
    // Every key this push writes is prefixed with it, so a repository that cannot see its own
    // root commit would write one set of keys and a full clone of the same corpus would write
    // another — and the mirror's delete step, which only touches its own prefix, would leave
    // the first set behind forever with nothing able to name it. A shallow clone is exactly
    // the case: `git log` in one does not reach the root, and the hash is `None`.
    let corpus = model.provenance.corpus_id.clone().ok_or_else(|| {
        anyhow::anyhow!(
            "this repository cannot see its own genesis commit, so a push has no corpus \
                 identity to key its vectors under.\n  \
                 A shallow clone is the usual cause — `git fetch --unshallow` and try again."
        )
    })?;
    let commit = model.provenance.commit.clone();
    let rows = index_rows(index)?;
    if rows.is_empty() {
        bail!("the index holds no rows — there is nothing to push");
    }

    let (vectors, truncated) = to_vectors(&rows, &corpus, &commit)?;
    let witness = request::witness(contract)?;

    let creds = creds::resolve_scope(&creds::index_scope(), &crate::env::Env::process())?;
    let client = Client::new(remote.clone(), creds)?;
    let session = Session::new(&client);

    if create {
        ensure_index(&session, &remote, contract.embedding_dim)?;
    }

    let keys: Vec<String> = vectors.iter().map(|v| v.key.clone()).collect();
    let plan = ops::plan_mirror(&session, &remote, &corpus, &keys).map_err(|e| {
        // The first request a push makes is a listing, so "there is no such index" arrives as
        // a 404 on `ListVectors` — a message about the wrong operation for a state that has an
        // obvious remedy.
        if e.fault == crate::s3vectors::response::Fault::Missing && !create {
            anyhow::anyhow!(
                "the vector index {} does not exist in bucket {}.\n  \
                 Run `yidam index push --create` to create it. Its dimension, distance metric \
                 and non-filterable metadata keys are fixed at creation and cannot be changed \
                 afterwards, which is why creating one is not the default.",
                remote.index,
                remote.bucket
            )
        } else {
            e.into()
        }
    })?;

    println!("{}", remote.describe());
    println!("  corpus:  {corpus} at {commit}");
    report_plan(&plan, truncated);

    // Checked before anything is written, and after the plan so that a `--dry-run` reports it
    // too: the whole point of a dry run is to find out what a push would do, and refusing is
    // something it would do.
    //
    // The fetch is here and the decision is in `ops`, which is ungated: this command is behind
    // two features, so a rule written inside it would be one no pull request compiles — the
    // split `s3vectors`' own module doc prescribes, and the reason `ops` takes the call as an
    // argument at all.
    match ops::witness_agreement(ops::fetch_witness(&session, &remote), contract) {
        Err(why) => bail!("{why}"),
        Ok(Some(note)) => println!("  note:    {note}"),
        Ok(None) => {}
    }

    if dry_run {
        // The canonical request, because it is the only artifact of a signing bug a person can
        // inspect — `vault push --dry-run` prints the same thing for the same reason.
        let sample = request::put_vectors(&remote, &vectors[..1])?;
        println!("\n--- canonical request (first PutVectors) ---");
        println!("{}", client.sign(&sample)?.canonical_request);
        println!("\nNothing was written. Drop --dry-run to apply.");
        return Ok(());
    }

    ops::apply_mirror(&session, &remote, &vectors, Some(&witness), &plan)?;
    println!(
        "\nPushed {} row(s); deleted {}.",
        plan.put,
        plan.delete.len()
    );
    Ok(())
}

/// Every index row as a vector on its way to the bucket, and how many had their text cut.
///
/// Split out so the assembly is testable without a transport. It is the part of this command
/// that decides *what would be written* — the key each node lands under and the metadata that
/// travels with it — and everything after it is I/O.
fn to_vectors(
    rows: &[crate::model::VectorRow],
    corpus: &str,
    commit: &str,
) -> Result<(Vec<OutVector>, usize)> {
    let mut vectors = Vec::with_capacity(rows.len());
    let mut truncated = 0usize;
    for row in rows {
        let key = request::vector_key(corpus, &row.path, row.passage)?;
        let (metadata, cut) = request::metadata(
            corpus,
            &row.class,
            &row.label,
            commit,
            row.passage,
            &row.text,
        )
        .with_context(|| format!("building the metadata for {}", row.path))?;
        if cut {
            truncated += 1;
        }
        vectors.push(OutVector {
            key,
            data: row.vector.clone(),
            metadata,
        });
    }
    Ok((vectors, truncated))
}

/// Create the index if it is not there, and refuse to write into one that disagrees.
///
/// The disagreement that matters is dimension: a `PutVectors` into an index of another
/// dimension fails per request, and a *query* against one silently cannot happen at all. The
/// metric matters for the same reason `response::score_from_distance` refuses a euclidean one.
fn ensure_index(session: &Session, remote: &RemoteIndex, dimension: i32) -> Result<()> {
    let dimension = u32::try_from(dimension)
        .map_err(|_| anyhow::anyhow!("the contract records a negative embedding_dim"))?;

    match session.call(&request::get_index(remote)) {
        Ok(body) => crate::s3vectors::response::disagreement(&body, dimension, &remote.index)
            .map_or_else(
                || {
                    println!("  index exists; not recreating it.");
                    Ok(())
                },
                |why| bail!(why),
            ),
        Err(e) if e.fault == crate::s3vectors::response::Fault::Missing => {
            session.call(&request::create_index(remote, dimension)?)?;
            println!("  created index {} ({dimension} dimensions).", remote.index);
            Ok(())
        }
        Err(e) => Err(e.into()),
    }
}

fn report_plan(plan: &MirrorPlan, truncated: usize) {
    println!("  write:   {} row(s) ({} new)", plan.put, plan.new);
    println!(
        "  delete:  {} row(s) no longer in the corpus",
        plan.delete.len()
    );
    if plan.untouched > 0 {
        println!(
            "  leave:   {} record(s) that are not this corpus's",
            plan.untouched
        );
    }
    // The roster, from the listing the plan already read. This is where the ids for a
    // `[index.remote.corpora]` table come from: a `--dry-run` asks the index who is in it and
    // writes nothing, which is the read-only way to find out (#835).
    for (id, rows) in &plan.others {
        println!("  shares:  {id} ({rows} row(s))");
    }
    if truncated > 0 {
        println!(
            "  note:    {truncated} row(s) had their text cut to fit the 40 KB metadata ceiling \
             (marked text_truncated)"
        );
    }
    for key in plan.delete.iter().take(10) {
        println!("    - {key}");
    }
    if plan.delete.len() > 10 {
        println!("    … and {} more", plan.delete.len() - 10);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::VectorRow;
    use crate::s3vectors::{MAX_METADATA_BYTES, META_KEY_CLASS, META_KEY_COMMIT, META_KEY_CORPUS};

    fn row(path: &str, text: &str) -> VectorRow {
        VectorRow {
            path: path.to_string(),
            class: "concept".to_string(),
            label: "A label".to_string(),
            text: text.to_string(),
            passage: 0,
            vector: vec![0.5, -0.5],
            properties: None,
            origin: None,
        }
    }

    /// The `properties` column stays home (#1029).
    ///
    /// A row's typed properties are carried by the local index for `retrieve --where`, and
    /// deliberately not forwarded to the remote one: the remote `retrieve` rejects a `where`
    /// as `where-remote`, and that rejection is honest only while nothing here writes the
    /// column into the metadata. Forward it and the rejection becomes a lie about an index
    /// that could have answered; this test is what makes forwarding it a decision rather than
    /// a drift.
    #[test]
    fn the_properties_column_is_not_forwarded() {
        let mut with = row("corpus/tenure/a.yml", "text a");
        with.properties = Some(r#"{"began":"1893"}"#.to_string());
        let (vectors, _) = to_vectors(&[with], "corpus", "abc").unwrap();
        let metadata = vectors[0].metadata.as_object().unwrap();
        assert!(
            !metadata.contains_key("properties")
                && !metadata
                    .values()
                    .any(|v| v.as_str().is_some_and(|s| s.contains("began"))),
            "{metadata:?}"
        );
    }

    /// Every row becomes one vector, keyed under the corpus, carrying the commit.
    ///
    /// Two rows and not one: a loop that wrote the first row's key for every vector would pass
    /// a single-row fixture, and the key is what the mirror's delete step diffs against.
    #[test]
    fn each_row_becomes_a_vector_keyed_under_the_corpus() {
        let rows = [
            row("corpus/concept/a.yml", "text a"),
            row("corpus/concept/b.yml", "text b"),
        ];
        let (vectors, truncated) = to_vectors(&rows, "abc123", "deadbee").unwrap();
        assert_eq!(truncated, 0);
        assert_eq!(
            vectors.iter().map(|v| v.key.as_str()).collect::<Vec<_>>(),
            vec!["abc123/corpus/concept/a.yml", "abc123/corpus/concept/b.yml"]
        );
        assert_eq!(vectors[0].data, vec![0.5, -0.5]);
        assert_eq!(vectors[0].metadata[META_KEY_CORPUS], "abc123");
        assert_eq!(vectors[0].metadata[META_KEY_CLASS], "concept");
        assert_eq!(vectors[0].metadata[META_KEY_COMMIT], "deadbee");
        assert_eq!(vectors[1].metadata["text"], "text b");
    }

    /// A row too large for the metadata ceiling is cut and counted, not dropped and not fatal.
    #[test]
    fn an_oversize_row_is_counted_as_truncated() {
        let rows = [
            row("a.yml", "short"),
            row("b.yml", &"x".repeat(MAX_METADATA_BYTES * 2)),
        ];
        let (vectors, truncated) = to_vectors(&rows, "abc123", "deadbee").unwrap();
        assert_eq!(truncated, 1, "the cut row was not counted");
        assert_eq!(vectors.len(), 2, "a row was dropped rather than cut");
        assert_eq!(
            vectors[1].metadata["text_truncated"],
            serde_json::json!(true)
        );
    }

    /// A path that cannot be keyed stops the push rather than being silently skipped: a node
    /// missing from the remote index is indistinguishable from one that was never there.
    #[test]
    fn a_path_that_cannot_be_keyed_fails_the_push() {
        let rows = [row(&"a/".repeat(600), "text")];
        assert!(to_vectors(&rows, "abc123", "deadbee").is_err());
    }
}
