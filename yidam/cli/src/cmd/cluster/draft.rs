//! A draft: what a server off loopback leaves in the vault, and what became of it (#429).
//!
//! The two halves of RFC-0029 §2.2 meet here and nowhere else. `yidam serve --drafts` calls
//! [`leave`] and [`outcome`]; [`super::drafts`] reads what the first wrote and writes what the
//! second reads. One module, so the names, the limits and the version of the two objects have
//! one definition.

use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use super::{bundle, OUT_REF};
use crate::deps::sha256_hex;
use crate::vault::{Area, Drafts, Found};

/// The version of a [`Draft`] and a [`Settled`].
///
/// Its own number, and not `CONTRACT_VERSION`: a workflow's pods run one image, but a server
/// and a sweep are two deployments that are upgraded apart.
pub(super) const DRAFT_FORMAT: u32 = 1;

/// A record is five short fields.
pub(super) const MAX_RECORD: u64 = 64 * 1024;
/// A proposal is a few lines in each of some files.
pub(super) const MAX_BUNDLE: u64 = 16 * 1024 * 1024;
/// Past this, checking one draft could outlast the pod's deadline on every sweep.
pub(super) const MAX_COMMITS: usize = 1000;

/// What a server says it drafted. The lander compares every field with the commits.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Draft {
    pub format_version: u32,
    /// The verified OAuth subject that asked, which `[serve.oauth.authors]` maps to a committer.
    pub subject: String,
    /// The commit it was drafted at, in full.
    pub base: String,
    /// The last commit of the draft, in full.
    pub commit: String,
    /// The digest of the bundle that carries it, which is that object's name.
    pub bundle: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Outcome {
    Landed,
    Refused,
}

/// What became of a draft, as `settled/<id>.json` holds it.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct Settled {
    pub format_version: u32,
    /// The draft's id: the digest of its record.
    pub draft: String,
    pub outcome: Outcome,
    /// The branch it stands on. Absent where it was refused.
    pub target: Option<String>,
    pub commit: Option<String>,
    /// Why it was refused. Absent where it landed.
    pub reason: Option<String>,
}

/// A sha256 as this tool writes one. Asked of whatever becomes part of an object's name.
pub(crate) fn is_digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

pub(super) fn record_name(id: &str) -> String {
    format!("{id}.json")
}

pub(super) fn bundle_name(digest: &str) -> String {
    format!("{digest}.bundle")
}

/// The record's version, read before the rest of it, or `None` where it has none.
pub(super) fn version_of(bytes: &[u8]) -> Option<u32> {
    #[derive(Deserialize)]
    struct Versioned {
        format_version: u32,
    }
    serde_json::from_slice::<Versioned>(bytes)
        .ok()
        .map(|v| v.format_version)
}

/// Leave the commits from `base` to the last of `commits`, in `repo`, for the lander. Returns
/// the draft's id.
///
/// The bundle first and the record last, so a server that dies in between leaves a file that
/// nothing reads. The limits are the lander's own: a draft over one would wait only to be
/// refused.
#[cfg_attr(not(feature = "serve-http"), allow(dead_code))]
pub(crate) fn leave(
    drafts: &dyn Drafts,
    repo: &Path,
    scratch: &Path,
    subject: &str,
    base: &str,
    commits: &[String],
) -> Result<String> {
    let Some(tip) = commits.last() else {
        bail!("a draft holds at least one commit");
    };
    if commits.len() > MAX_COMMITS {
        bail!(
            "it is {} commits, and a draft may hold {MAX_COMMITS}",
            commits.len()
        );
    }
    crate::cmd::propose::write::git(repo, None, &["update-ref", OUT_REF, tip], None)?;
    let file = scratch.join("out.bundle");
    bundle::create(repo, &file, &[&format!("{base}..{OUT_REF}")])?;
    let bytes = std::fs::read(&file).with_context(|| format!("reading {}", file.display()))?;
    if bytes.len() as u64 > MAX_BUNDLE {
        bail!(
            "its bundle is {} bytes, and a draft may hold {MAX_BUNDLE}",
            bytes.len()
        );
    }
    let digest = sha256_hex(&bytes);
    let record = serde_json::to_vec(&Draft {
        format_version: DRAFT_FORMAT,
        subject: subject.to_string(),
        base: base.to_string(),
        commit: tip.clone(),
        bundle: digest.clone(),
    })
    .context("serializing the draft's record")?;
    let id = sha256_hex(&record);
    drafts.write(Area::Incoming, &bundle_name(&digest), &bytes)?;
    drafts.write(Area::Incoming, &record_name(&id), &record)?;
    Ok(id)
}

/// What the lander recorded about draft `id`, or `None` where it has recorded nothing.
#[cfg_attr(not(feature = "serve-http"), allow(dead_code))]
pub(crate) fn outcome(drafts: &dyn Drafts, id: &str) -> Result<Option<Settled>> {
    let bytes = match drafts.read(Area::Settled, &record_name(id), MAX_RECORD)? {
        Found::Absent => return Ok(None),
        Found::Unreadable(why) => bail!("the outcome of draft {id} cannot be read: {why}"),
        Found::Bytes(bytes) => bytes,
    };
    if let Some(v) = version_of(&bytes).filter(|v| *v != DRAFT_FORMAT) {
        bail!(
            "the outcome of draft {id} is format_version {v}, and this server reads \
             {DRAFT_FORMAT}: the server and the sweep run different releases"
        );
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .with_context(|| format!("the outcome of draft {id} does not parse"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vault::Store as _;

    /// The lander refuses a draft past its limits, so one is refused where it is made, and
    /// nothing is left in the vault to be refused later.
    #[test]
    fn a_draft_past_the_landers_limit_is_not_left() {
        let dir = tempfile::tempdir().unwrap();
        let store = crate::vault::FileStore::new(dir.path().join("vault"));
        let commits = vec!["0".repeat(40); MAX_COMMITS + 1];
        for commits in [&commits[..], &[]] {
            let err = leave(store.drafts(), dir.path(), dir.path(), "s", "b", commits).unwrap_err();
            assert!(err.to_string().contains("commit"), "{err:#}");
        }
        assert!(!dir.path().join("vault").exists());
    }
}
