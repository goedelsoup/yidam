use anyhow::{bail, Context, Result};
use std::path::Path;
use std::time::Duration;

use super::config::LockedPackage;
use super::fetch_limits::{FetchLimits, IDLE_VAR, TOTAL_VAR};

// ── fetch ─────────────────────────────────────────────────────────────────────

/// Fetch `url` under the two limits in [`super::fetch_limits`].
///
/// reqwest's `read_timeout` is the idle limit: one timer started when the request is made, so
/// it covers connecting and waiting for the response head, then it is re-armed for every read
/// of the body (reqwest `async_impl/client.rs` `PendingRequest::poll`, `async_impl/body.rs`
/// `ReadTimeoutBody`). The whole-fetch limit is a `tokio::time::timeout` around the lot rather
/// than reqwest's own `timeout`, so the two failures are told apart by which one fired and not
/// by the clock.
pub async fn fetch_bytes(url: &str) -> Result<Vec<u8>> {
    let limits = FetchLimits::from_env(&|k| std::env::var(k).ok()).map_err(anyhow::Error::msg)?;
    match tokio::time::timeout(limits.total, fetch_idle_bounded(url, limits.idle)).await {
        Ok(fetched) => fetched,
        Err(_) => bail!(
            "GET {url} timed out: the fetch took more than {} s in all (the whole-fetch limit); \
             set {TOTAL_VAR} to allow longer",
            limits.total.as_secs()
        ),
    }
}

async fn fetch_idle_bounded(url: &str, idle: Duration) -> Result<Vec<u8>> {
    let idle_error = || {
        anyhow::anyhow!(
            "GET {url} timed out: no bytes for {} s (the idle limit); set {IDLE_VAR} to wait \
             longer",
            idle.as_secs()
        )
    };
    let client = reqwest::Client::builder()
        .user_agent("yidam-tonpa/0.1")
        .read_timeout(idle)
        .build()
        .context("building HTTP client")?;
    let resp = match client.get(url).send().await {
        Ok(r) => r,
        Err(e) if e.is_timeout() => return Err(idle_error()),
        Err(e) => return Err(anyhow::Error::new(e).context(format!("GET {url}"))),
    };
    if !resp.status().is_success() {
        bail!("HTTP {} fetching {url}", resp.status());
    }
    match resp.bytes().await {
        Ok(b) => Ok(b.to_vec()),
        Err(e) if e.is_timeout() => Err(idle_error()),
        Err(e) => Err(anyhow::Error::new(e).context(format!("reading response body from {url}"))),
    }
}

// ── hash ──────────────────────────────────────────────────────────────────────

// In `crate::deps`, which is not behind the `tonpa` feature, so `doctor` can ask whether an
// installed bundle matches the lock in a build that cannot fetch one.
pub use crate::deps::sha256_hex;

// ── extract ───────────────────────────────────────────────────────────────────

// In `crate::deps`, beside `verify_installed` that hashes what it writes: `cluster ask` unpacks
// a peer it took from the vault, in a build that may have no `tonpa` feature to fetch with.
pub use crate::deps::extract_bundle;

// ── install ───────────────────────────────────────────────────────────────────

pub async fn install_package(
    name: &str,
    url: &str,
    tonpa_dir: &Path,
    expected_sha256: Option<&str>,
) -> Result<LockedPackage> {
    println!("  fetching {url} …");
    let data = fetch_bytes(url).await?;
    let sha256 = sha256_hex(&data);

    if let Some(expected) = expected_sha256 {
        if sha256 != expected {
            bail!("hash mismatch for {name}\n  expected: {expected}\n  got:      {sha256}");
        }
    }

    let dest = tonpa_dir.join(name);
    println!("  extracting {name} ({} bytes) …", data.len());
    let (manifest, malformed) = extract_bundle(&data, &dest)?;

    // Said, not swallowed. The install still proceeds — the corpus files are on disk and
    // readable, which is what a dependency is for — but the three lock fields below are about
    // to be written as `None`, and `None` is indistinguishable from a bundle built before the
    // fields existed. `doctor`'s `corpora` line reports the same state on a later run.
    if let Some(why) = malformed {
        eprintln!(
            "  warning: {name}'s manifest.yml does not parse ({why}) — pinning it \
             without a commit, genesis or index model"
        );
    }

    let nodes = corpus_nodes(name, &dest);
    let dims = read_index_dims(&dest);

    println!(
        "  installed {name} — {nodes} nodes, model: {}",
        manifest.vector_index_model.as_deref().unwrap_or("none")
    );

    Ok(LockedPackage {
        name: name.to_string(),
        url: url.to_string(),
        sha256,
        commit: manifest.commit,
        genesis: manifest.genesis,
        model: manifest.vector_index_model,
        dims,
        nodes: Some(nodes),
        rev: None,
        export: None,
        export_sha256: None,
    })
}

/// Re-extract a package from its cached `bundle.yiz` without re-fetching.
/// Not wired to a CLI subcommand yet.
#[allow(dead_code)]
pub fn reinstall_from_cache(name: &str, tonpa_dir: &Path) -> Result<()> {
    let bundle_path = tonpa_dir.join(name).join("bundle.yiz");
    if !bundle_path.exists() {
        bail!("no cached bundle for '{name}' — run `yidam tonpa install` to fetch");
    }
    let data = std::fs::read(&bundle_path)?;
    let dest = tonpa_dir.join(name);
    extract_bundle(&data, &dest)?;
    println!("  reinstalled {name} from cache");
    Ok(())
}

// ── verify ────────────────────────────────────────────────────────────────────

pub use crate::deps::verify_installed;

// ── private helpers ───────────────────────────────────────────────────────────

/// The nodes the graph reads from the package unpacked at `dest`, for the lock's `nodes`.
///
/// Counted by the model's own reader, so a class file beside the class directories is not a
/// node here either (#1945). Both install routes, fetched and pinned, call this.
pub fn corpus_nodes(name: &str, dest: &Path) -> u64 {
    crate::model::dependency_corpus_nodes(&dest.join("corpus"), name).len() as u64
}

fn read_index_dims(dest: &Path) -> Option<u32> {
    let text = std::fs::read_to_string(dest.join("index").join("meta.json")).ok()?;
    let v: serde_json::Value = serde_json::from_str(&text).ok()?;
    v["dim"].as_u64().map(|d| d as u32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `install_package` locks for a bundle `yidam bundle` wrote: its three nodes, not
    /// its three nodes and two class files (#1945). The bundle's own layout, unpacked.
    #[test]
    fn corpus_nodes_counts_what_the_model_reads_of_an_unpacked_bundle() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dest = crate::paths::tonpa_dir(tmp.path()).join("upstream");
        let corpus = dest.join("corpus");
        for (file, body) in [
            ("gage.ont.yml", "class: gage\n"),
            ("gage/canyon-outlet.yml", "label: Canyon outlet\n"),
            ("gage/mill-creek.yml", "label: Mill creek\n"),
            ("site.ont.yml", "class: site\n"),
            ("site/dam.yml", "label: Dam\n"),
        ] {
            let path = corpus.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        }
        std::fs::write(dest.join("manifest.yml"), "instances: 3\n").unwrap();

        assert_eq!(corpus_nodes("upstream", &dest), 3);
        // The graph's own read of the installed package agrees with the lock.
        assert_eq!(
            crate::model::dependency_nodes(tmp.path(), "upstream").len(),
            3
        );
    }
}
