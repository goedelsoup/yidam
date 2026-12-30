//! A path dependency pinned to a commit (#1466): a sibling corpus read **at a sha**, out of
//! its object store, and never out of its working tree.
//!
//! The two existing forms each give up something a repository with local siblings and no
//! releases needs. A fetched dependency is pinned but needs a published `bundle.yiz`; a path
//! dependency needs nothing published but is unpinned by design, because a working tree that
//! changes under you has no moment to record. A commit is such a moment, and git already
//! holds it.
//!
//! **Materialised, not read through.** The corpus at the pin is written to
//! `.yidam/tonpa/<name>/` — the directory a fetched bundle unpacks to, with a `manifest.yml`
//! naming the commit — so every reader of an installed dependency reads this one without
//! learning a third form: `query`, `lint`'s citation checks (which take the pin from the
//! manifest), `check-diff`'s vocabulary, `serve`. A reader that ran `git show <sha>:…` itself
//! would have to exist once per reader, and each would need the sibling on disk at read time.

use anyhow::{bail, Context, Result};
use std::path::{Component, Path, PathBuf};

use super::config::LockedPackage;
use crate::git::Git;

/// The corpus directory, as git names it inside a commit.
const CORPUS: &str = ".yidam/corpus";

/// The roles directory, as git names it inside a commit (RFC-0079 §11).
const ROLES: &str = ".yidam/roles";

/// Resolve `rev` in `sibling` to the full SHA of a commit.
///
/// Stored resolved, never as given. An abbreviation is a pin only until the sibling grows
/// enough objects to make it ambiguous, and a branch or tag name is not a pin at all.
pub fn resolve(sibling: &Path, rev: &str) -> Result<String> {
    if !sibling.is_dir() {
        bail!("no repository at {}", sibling.display());
    }
    Git::new(sibling)
        .args(["rev-parse", "--verify", "--quiet"])
        .rev(format!("{rev}^{{commit}}"))
        .try_run()
        .filter(|s| !s.is_empty())
        .with_context(|| format!("`{rev}` is not a commit in {}", sibling.display()))
}

/// Every file under `.yidam/corpus/` at `sha`, relative to the corpus directory, with its
/// bytes, read as [`read_tree_at`] reads. An empty corpus is an error: the sibling is not a
/// yidam repository at `sha`.
pub fn read_corpus_at(sibling: &Path, sha: &str) -> Result<Vec<(String, Vec<u8>)>> {
    let files = read_tree_at(sibling, sha, CORPUS)?;
    if files.is_empty() {
        bail!(
            "{} has no {CORPUS}/ at {sha} — a path dependency points at a yidam repository",
            sibling.display()
        );
    }
    Ok(files)
}

/// Every role's files under `.yidam/roles/<role>/` at `sha`, keyed by role name, each
/// relative to its role's directory (RFC-0079 §11). Empty when the sibling has no role at
/// `sha`, which is not an error: most dependencies are subjects only. A file directly under
/// `.yidam/roles/` belongs to no role and is not carried.
pub fn read_roles_at(sibling: &Path, sha: &str) -> Result<RoleTrees> {
    let mut roles = RoleTrees::new();
    for (rel, bytes) in read_tree_at(sibling, sha, ROLES)? {
        if let Some((role, path)) = rel.split_once('/') {
            roles
                .entry(role.to_string())
                .or_default()
                .push((path.to_string(), bytes));
        }
    }
    Ok(roles)
}

/// Is `locked` a pin whose sibling has roles at its commit that the lock does not hash?
///
/// What a CLI from before the field leaves behind when it rewrites the lock (RFC-0079 §11).
/// The installed copy may still verify, so `install` and `update` ask this before reusing
/// one. `false` when the sibling cannot be read: nothing here can tell, and the corpus check
/// reports a missing sibling on its own.
pub fn roles_unlocked(sibling: &Path, locked: &LockedPackage) -> bool {
    let Some(rev) = locked.rev.as_deref() else {
        return false;
    };
    locked.roles.is_empty() && read_roles_at(sibling, rev).is_ok_and(|r| !r.is_empty())
}

/// The roles whose installed files under `<tonpa_dir>/<name>/roles/` are not the ones
/// `locked` hashes: edited, missing, or present and unlocked. Sorted.
pub fn moved_roles(tonpa_dir: &Path, locked: &LockedPackage) -> Result<Vec<String>> {
    let on_disk = crate::deps::roles_digests(&tonpa_dir.join(&locked.name).join("roles"))?;
    let mut moved: Vec<String> = locked
        .roles
        .keys()
        .chain(on_disk.keys())
        .filter(|r| locked.roles.get(*r) != on_disk.get(*r))
        .cloned()
        .collect();
    moved.sort();
    moved.dedup();
    Ok(moved)
}

/// Role name to its files, as [`read_roles_at`] returns them.
pub type RoleTrees = std::collections::BTreeMap<String, Vec<(String, Vec<u8>)>>;

/// Every blob under `prefix` at `sha`, relative to `prefix`, with its bytes; empty when there
/// is none.
///
/// `ls-tree` then one `cat-file --batch`, rather than `git archive`: an archive honours the
/// sibling's `export-ignore` and `export-subst` attributes, so it can omit a file or rewrite
/// one, and a pin that silently differs from the commit it names is the defect this exists
/// to remove. Blobs only — a symlink (mode `120000`) is a path, not content, and a submodule
/// has no blob here to read.
///
/// No `--full-tree`: the sibling's root may sit below its repository's top, and `prefix` is
/// named from the root, so git reads it from there and names each path from there (#2338).
fn read_tree_at(sibling: &Path, sha: &str, prefix: &str) -> Result<Vec<(String, Vec<u8>)>> {
    let listing = Git::new(sibling)
        .args(["ls-tree", "-r", "-z"])
        .rev(sha)
        .paths([prefix])
        .output()?;
    if !listing.status.success() {
        bail!(
            "git ls-tree {sha} in {} failed: {}",
            sibling.display(),
            String::from_utf8_lossy(&listing.stderr).trim()
        );
    }

    let mut files: Vec<(String, String)> = Vec::new(); // (rel, oid)
    for record in listing.stdout.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let record = String::from_utf8_lossy(record);
        // <mode> SP <type> SP <oid> TAB <path>
        let Some((meta, path)) = record.split_once('\t') else {
            bail!("unreadable ls-tree record: {record}");
        };
        let mut meta = meta.split(' ');
        let (Some(mode), Some(kind), Some(oid)) = (meta.next(), meta.next(), meta.next()) else {
            bail!("unreadable ls-tree record: {record}");
        };
        if kind != "blob" || mode == "120000" {
            continue;
        }
        let Some(rel) = path.strip_prefix(prefix).and_then(|r| r.strip_prefix('/')) else {
            continue;
        };
        files.push((rel.to_string(), oid.to_string()));
    }
    if files.is_empty() {
        return Ok(Vec::new());
    }

    let request: String = files.iter().map(|(_, oid)| format!("{oid}\n")).collect();
    let out = Git::new(sibling)
        .args(["cat-file", "--batch"])
        .stdin(request.into_bytes())
        .output()?;
    if !out.status.success() {
        bail!(
            "git cat-file in {} failed: {}",
            sibling.display(),
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let blobs = parse_batch(&out.stdout, files.len())?;
    Ok(files.into_iter().map(|(rel, _)| rel).zip(blobs).collect())
}

/// `path` at `sha`, named from the sibling's root as [`read_tree_at`]'s `ls-tree` names it.
///
/// Without the `./` git names it from the top of the repository, which is another corpus where
/// the sibling sits below one.
fn own_path(sha: &str, path: &str) -> String {
    format!("{sha}:./{path}")
}

/// The `cat-file --batch` response: `<oid> <type> <size>\n<size bytes>\n` per object, in the
/// order requested. Every object must be there; a missing one is an error rather than a
/// shorter corpus.
fn parse_batch(mut out: &[u8], expected: usize) -> Result<Vec<Vec<u8>>> {
    let mut blobs = Vec::with_capacity(expected);
    for _ in 0..expected {
        let Some(nl) = out.iter().position(|b| *b == b'\n') else {
            bail!("cat-file --batch ended early");
        };
        let header = String::from_utf8_lossy(&out[..nl]).into_owned();
        out = &out[nl + 1..];
        let size: usize = header
            .split(' ')
            .nth(2)
            .and_then(|s| s.parse().ok())
            .with_context(|| format!("cat-file --batch: {header}"))?;
        if out.len() < size + 1 {
            bail!("cat-file --batch ended inside an object: {header}");
        }
        blobs.push(out[..size].to_vec());
        out = &out[size + 1..];
    }
    Ok(blobs)
}

/// What `manifest.yml` records for a pinned path, in the field names a bundle uses so that
/// [`crate::deps::BundleManifest`] reads it unchanged. `source` and `path` are the additions,
/// and the manifest format already tolerates fields a reader does not know.
#[derive(serde::Serialize)]
struct Manifest<'a> {
    bundle_version: &'a str,
    source: &'a str,
    path: &'a str,
    commit: &'a str,
    genesis: Option<String>,
    genesis_hash: Option<String>,
    /// The name the dependency is published under (RFC-0064 §2.2), the field
    /// [`crate::deps::shadowed`] compares.
    corpus_id: Option<String>,
    instances: usize,
    vector_index_model: Option<String>,
}

/// The export's bytes at `sha`, read out of the object store like the corpus is.
///
/// Refused when the path is not a plain relative path inside the repository, and when the
/// tree at `sha` has no blob there, naming both.
fn read_export_at(sibling: &Path, sha: &str, export: &str) -> Result<Vec<u8>> {
    let path = Path::new(export);
    if path.as_os_str().is_empty() || !path.components().all(|c| matches!(c, Component::Normal(_)))
    {
        bail!("export `{export}` is not a path inside the dependency's repository");
    }
    let out = Git::new(sibling)
        .args(["cat-file", "blob"])
        .rev(own_path(sha, export))
        .output()?;
    if !out.status.success() {
        bail!(
            "{} has no file {export} at {sha}\n  an export is read at the pinned commit, never \
             from the working tree",
            sibling.display()
        );
    }
    Ok(out.stdout)
}

/// The commit on `rev`'s history that last wrote `export`, which is where a pack computed
/// from the corpus lands (RFC-0063 §0.2).
pub fn last_write(sibling: &Path, rev: &str, export: &str) -> Result<String> {
    Git::new(sibling)
        .args(["log", "-1", "--format=%H"])
        .rev(rev)
        .paths([export])
        .try_run()
        .filter(|s| !s.is_empty())
        .with_context(|| {
            format!(
                "no commit on {rev}'s history in {} writes {export}",
                sibling.display()
            )
        })
}

/// The tree id of `.yidam/corpus` at `commit`, or `None` when the commit has none.
fn corpus_tree(sibling: &Path, commit: &str) -> Option<String> {
    Git::new(sibling)
        .args(["rev-parse", "--verify", "--quiet"])
        .rev(own_path(commit, CORPUS))
        .try_run()
        .filter(|s| !s.is_empty())
}

/// Refuse when the corpus at `at` is not the corpus at `written`, the commit that last wrote
/// the export. Git trees only, so it holds for any export shape (RFC-0063 §1).
///
/// A commit with no corpus is refused too: two absent trees are equal, and an export computed
/// from no corpus has nothing at the pin to be checked against.
pub fn same_corpus(sibling: &Path, written: &str, at: &str, export: &str) -> Result<()> {
    let Some(here) = corpus_tree(sibling, at) else {
        bail!(
            "{} has no {CORPUS} at {at}\n  an export is checked against the corpus at its pin",
            sibling.display()
        );
    };
    if corpus_tree(sibling, written).as_deref() != Some(here.as_str()) {
        bail!(
            "the corpus moved after {export} was last written\n  written at: {written}\n  \
             corpus at:  {at}\n  recompute the export in {} and commit it",
            sibling.display()
        );
    }
    Ok(())
}

/// Write the sibling's corpus at `sha` to `<tonpa_dir>/<name>/`, and the lock entry for it.
///
/// `expected` is the entry the lock already holds, when it holds one for this commit. The
/// same commit cannot produce different content, so a mismatch means the lock was edited or
/// the digest's definition moved — either way not something to paper over by re-pinning.
/// Its export hash is compared only when it locked the export declared now.
///
/// `export`, when declared, is read at `sha` too, checked as new as the corpus there, and
/// unpacked to `export/<file name>` beside it (RFC-0063 §1). Every check runs before the
/// previous copy is touched.
///
/// The previous copy is replaced whole, by [`super::install::swap_in`]. A file the pin moved past
/// would otherwise outlive it and be read as part of the new one.
///
/// A commit whose corpus or roles hold a git directory is refused (#2955), and the previous copy
/// stays. It is looked for among the paths first, then in what was written, since a disk may take
/// two names for one.
pub fn materialize(
    name: &str,
    rel: &str,
    sibling: &Path,
    sha: &str,
    export: Option<&str>,
    tonpa_dir: &Path,
    expected: Option<&LockedPackage>,
) -> Result<LockedPackage> {
    let entries = read_corpus_at(sibling, sha)?;
    let digest = crate::deps::tree_digest(&entries);
    if let Some(expected) = expected {
        if digest != expected.sha256 {
            bail!(
                "{name} at {sha} does not match tonpa.lock\n  expected: {}\n  got:      {digest}",
                expected.sha256
            );
        }
    }

    // The roles travel with the pin (RFC-0079 §11), each hashed on its own so a drift names
    // the role that moved. An entry locked by a CLI from before the field has none to hold
    // these to; that one is filled rather than refused, as `tonpa install` is how it heals.
    let roles = read_roles_at(sibling, sha)?;
    let role_digests: std::collections::BTreeMap<String, String> = roles
        .iter()
        .map(|(role, files)| (role.clone(), crate::deps::tree_digest(files)))
        .collect();
    if let Some(expected) = expected.filter(|e| !e.roles.is_empty()) {
        for role in expected.roles.keys().chain(role_digests.keys()) {
            let (want, got) = (expected.roles.get(role), role_digests.get(role));
            if want != got {
                bail!(
                    "{name}'s role {role} at {sha} does not match tonpa.lock\n  expected: {}\n  \
                     got:      {}",
                    want.map_or("no such role", String::as_str),
                    got.map_or("no such role", String::as_str)
                );
            }
        }
    }

    let paths: Vec<String> = entries
        .iter()
        .map(|(file, _)| format!("corpus/{file}"))
        .chain(roles.iter().flat_map(|(role, files)| {
            files
                .iter()
                .map(move |(file, _)| format!("roles/{role}/{file}"))
        }))
        .collect();
    // As git names them: a role may be called `..`, and joining it would hide that.
    if let Some(path) = paths
        .iter()
        .find(|p| p.split('/').any(|part| matches!(part, "" | "." | "..")))
    {
        bail!("{name} at {sha} has a path outside itself: {path}");
    }
    if let Some(path) = crate::deps::first_in_git_dir(&paths)? {
        return Err(holds_git_dir(name, sha, path));
    }

    let export = match export {
        Some(path) => {
            let bytes = read_export_at(sibling, sha, path)?;
            same_corpus(sibling, &last_write(sibling, sha, path)?, sha, path)?;
            let hash = crate::deps::sha256_hex(&bytes);
            if let Some(want) = expected
                .filter(|e| e.export.as_deref() == Some(path))
                .and_then(|e| e.export_sha256.as_deref())
            {
                if hash != want {
                    bail!(
                        "{name}'s export {path} at {sha} does not match tonpa.lock\n  \
                         expected: {want}\n  got:      {hash}"
                    );
                }
            }
            let file = crate::deps::export_file(name, tonpa_dir, path)
                .with_context(|| format!("export `{path}` names no file"))?;
            Some((path, bytes, hash, file))
        }
        None => None,
    };

    let instances = entries.iter().filter(|(f, _)| f.contains('/')).count();
    let (genesis_hash, genesis, corpus_id) = identity_at(sibling, sha)?;
    let manifest = Manifest {
        bundle_version: crate::deps::BUNDLE_VERSION,
        source: "path",
        path: rel,
        commit: sha,
        genesis: genesis.clone(),
        genesis_hash,
        corpus_id,
        instances,
        vector_index_model: None,
    };
    let manifest = yidam_core::yaml::to_string(&manifest).context("serialising manifest.yml")?;
    let dest = tonpa_dir.join(name);
    super::install::swap_in(tonpa_dir, name, |fresh| {
        write_tree(&fresh.join("corpus"), &entries, name, sha, "corpus")?;
        for (role, files) in &roles {
            write_tree(&fresh.join("roles").join(role), files, name, sha, "role")?;
        }
        std::fs::write(fresh.join("manifest.yml"), &manifest)?;
        if let Some((_, bytes, _, file)) = &export {
            let file = fresh.join(file.strip_prefix(&dest)?);
            if let Some(parent) = file.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::write(&file, bytes).with_context(|| format!("writing {}", file.display()))?;
        }
        match crate::deps::git_dir_on_disk(fresh) {
            Some(at) => {
                let at = crate::paths::rel_to(fresh, &at);
                Err(holds_git_dir(name, sha, &at))
            }
            None => Ok(()),
        }
    })?;

    Ok(LockedPackage {
        name: name.to_string(),
        url: rel.to_string(),
        sha256: digest,
        commit: Some(sha.to_string()),
        uncommitted: false,
        genesis,
        model: None,
        dims: None,
        nodes: Some(super::install::corpus_nodes(name, &dest)),
        rev: Some(sha.to_string()),
        export: export.as_ref().map(|(path, ..)| path.to_string()),
        export_sha256: export.map(|(_, _, hash, _)| hash),
        roles: role_digests,
        public_base: super::install::usable(name, base_at(sibling, sha)),
    })
}

/// Hold the sibling at `locked`'s commit to `locked`, as [`materialize`] holds a commit to the
/// entry already locked for it, and return its roles. Writes nothing: what reads a pin in
/// place of its installed copy (RFC-0085 §2, a seat read at two pins) reads it from here.
///
/// The corpus digest, each role's digest when the entry hashes roles, and the export's hash
/// when the entry locked one, each against the bytes at the commit.
pub fn verify_at(name: &str, sibling: &Path, locked: &LockedPackage) -> Result<RoleTrees> {
    let Some(sha) = locked.rev.as_deref() else {
        bail!("{name} is not a pinned path dependency: its tonpa.lock entry names no rev");
    };
    let digest = crate::deps::tree_digest(&read_corpus_at(sibling, sha)?);
    if digest != locked.sha256 {
        bail!(
            "{name} at {sha} does not match tonpa.lock\n  expected: {}\n  got:      {digest}",
            locked.sha256
        );
    }
    let roles = read_roles_at(sibling, sha)?;
    if !locked.roles.is_empty() {
        let got: std::collections::BTreeMap<String, String> = roles
            .iter()
            .map(|(role, files)| (role.clone(), crate::deps::tree_digest(files)))
            .collect();
        for role in locked.roles.keys().chain(got.keys()) {
            let (want, got) = (locked.roles.get(role), got.get(role));
            if want != got {
                bail!(
                    "{name}'s role {role} at {sha} does not match tonpa.lock\n  expected: {}\n  \
                     got:      {}",
                    want.map_or("no such role", String::as_str),
                    got.map_or("no such role", String::as_str)
                );
            }
        }
    }
    if let (Some(path), Some(want)) = (&locked.export, &locked.export_sha256) {
        let hash = crate::deps::sha256_hex(&read_export_at(sibling, sha, path)?);
        if hash != *want {
            bail!(
                "{name}'s export {path} at {sha} does not match tonpa.lock\n  expected: \
                 {want}\n  got:      {hash}"
            );
        }
    }
    Ok(roles)
}

/// The refusal of a pin that would install a git directory, `at` being where it is or a path in it.
fn holds_git_dir(name: &str, sha: &str, at: &str) -> anyhow::Error {
    anyhow::anyhow!(
        "{name} at {sha} holds a git directory at {at}, which a pin does not install\n  \
         take it out of the corpus there, commit, and pin that commit"
    )
}

/// Write `files` under `dir`, refusing a path that would land outside it.
fn write_tree(
    dir: &Path,
    files: &[(String, Vec<u8>)],
    name: &str,
    sha: &str,
    what: &str,
) -> Result<()> {
    for (file, bytes) in files {
        let rel_path = Path::new(file);
        if !rel_path
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
        {
            bail!("{name} at {sha} has a {what} path outside itself: {file}");
        }
        let target = dir.join(rel_path);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&target, bytes).with_context(|| format!("writing {}", target.display()))?;
    }
    Ok(())
}

/// The genesis hash, the genesis date and the corpus id the pinned commit carries.
///
/// A projection's mode and id are read out of the commit too, like the corpus is: a sibling
/// that was authored at the pin and projected since, or the reverse, is named as it was at the
/// pin. A projection has no genesis of its own (RFC-0064 §2.2), so both genesis fields are
/// `None` for one.
fn identity_at(
    sibling: &Path,
    sha: &str,
) -> Result<(Option<String>, Option<String>, Option<String>)> {
    let blob = |path: &str| {
        Git::new(sibling)
            .args(["cat-file", "blob"])
            .rev(own_path(sha, path))
            .try_run()
    };
    // The sibling's own pin at that commit, not this repository's (#2592).
    let pin = crate::newer::PinAt::Commit(sibling.to_path_buf(), sha.to_string());
    let mode = match blob(".yidam/config.toml") {
        Some(text) => crate::projection::parse_mode(&text)
            .map_err(|e| crate::newer::explain(e.context(format!("at {sha}")), &pin))?,
        None => crate::projection::CorpusMode::Authored,
    };
    if let Some(by) = mode.generated_by() {
        let text = blob(crate::projection::CORPUS_TOML).with_context(|| {
            format!(
                "{} is a projection at {sha} and has no {} there",
                sibling.display(),
                crate::projection::CORPUS_TOML
            )
        })?;
        let id = crate::projection::parse_declared_id(&text, by)
            .map_err(|e| crate::newer::explain(e, &pin))?;
        return Ok((None, None, Some(id)));
    }
    let (hash, date) = genesis_of(sibling, sha);
    let id = hash.as_deref().map(crate::s3vectors::request::corpus_id);
    Ok((hash, date, id))
}

/// The public base `sibling`'s corpus declares at `sha` (#2568), `None` when it declares none,
/// and an error saying why when it declares one that is not to be used.
///
/// A corpus that declares a private path a site is built from has none: `export` refuses it
/// whole, so no page is behind the address and a link would name a node its owner withheld. Held
/// at the same commit, and stricter than `export` in one way: a local policy that allows the
/// export is not consulted.
pub fn base_at(sibling: &Path, sha: &str) -> Result<Option<String>> {
    let Some(config) = file_at(sibling, sha, crate::public_base::DECLARED_IN)? else {
        return Ok(None);
    };
    let Some(base) = crate::public_base::in_config(&config)? else {
        return Ok(None);
    };
    let declared = file_at(sibling, sha, ".yidam/private-paths")?.unwrap_or_default();
    let private = crate::vault::parse_private_paths(&declared, |_| false)?;
    let mut sources = crate::vault::derived_sources(crate::vault::Derived::Bundle).to_vec();
    sources.push(crate::public_base::DECLARED_IN);
    let within = |a: &str, b: &str| a == b || a.starts_with(&format!("{b}/"));
    for path in &private {
        if sources.iter().any(|s| within(path, s) || within(s, path))
            && holds_content_at(sibling, sha, path)?
        {
            bail!("it declares a public base, and {path} private, so no site is published from it");
        }
    }
    Ok(Some(base))
}

/// The text of the regular file at `path` in `sha`, named from the sibling's root, or `None`
/// where there is none. Anything else there, a symlink or a directory, is an error.
fn file_at(sibling: &Path, sha: &str, path: &str) -> Result<Option<String>> {
    let listed = Git::new(sibling)
        .args(["ls-tree"])
        .rev(sha)
        .paths([path])
        .run()?;
    if listed.trim().is_empty() {
        return Ok(None);
    }
    if !listed.starts_with("100") {
        bail!("{path} is not a file at {sha}");
    }
    Git::new(sibling)
        .args(["cat-file", "blob"])
        .rev(own_path(sha, path))
        .run()
        .map(Some)
}

/// `vault::holds_content` for a path at `sha`: anything there but a placeholder.
fn holds_content_at(sibling: &Path, sha: &str, path: &str) -> Result<bool> {
    let listed = Git::new(sibling)
        .args(["ls-tree", "-r", "-z", "--name-only"])
        .rev(sha)
        .paths([path])
        .run()?;
    Ok(listed
        .split('\0')
        .filter(|f| !f.is_empty())
        .any(|f| f == path || !crate::vault::is_placeholder(Path::new(f))))
}

/// The root commit `sha` descends from, and its date — the identity a bundle's manifest
/// carries. Read from the pinned commit's history rather than the sibling's HEAD, which may
/// be on another branch entirely. `None` in a shallow clone, and for a sibling that is not the
/// top of its repository, for the reasons [`crate::git::genesis_hash`] gives.
fn genesis_of(sibling: &Path, sha: &str) -> (Option<String>, Option<String>) {
    if !crate::git::is_repository_root(sibling) || crate::git::is_shallow(sibling) {
        return (None, None);
    }
    let hash = Git::new(sibling)
        .args(["rev-list", "--max-parents=0"])
        .rev(sha)
        .lines()
        .and_then(|l| l.into_iter().next())
        .filter(|s| !s.is_empty());
    let date = hash.as_ref().and_then(|h| {
        Git::new(sibling)
            .args(["log", "-1", "--format=%as"])
            .rev(h)
            .try_run()
            .filter(|s| !s.is_empty())
    });
    (hash, date)
}

/// Where tonpa keeps a commit it fetched, under `.yidam/tonpa/`: one repository per name with
/// nothing checked out, removed when the install that made it returns. The dot keeps it from
/// being a dependency's own directory.
///
/// Not a bare repository. Every reader here names a path as `<sha>:./<path>`, from the
/// sibling's own root, and git refuses that form where there is no working tree.
const FETCH_DIR: &str = ".fetch";

/// The transports a `remote` may name. git also reads `ext::<command>` as a remote and runs
/// the command, and a `tonpa.toml` arrives by clone.
const REMOTE_SCHEMES: &[&str] = &["https://", "ssh://", "file://"];

/// Why `remote` cannot be fetched from, or `None` when it can.
pub fn remote_refusal(remote: &str) -> Option<String> {
    if REMOTE_SCHEMES.iter().any(|s| remote.starts_with(s)) {
        return None;
    }
    Some(format!(
        "remote `{remote}` is not fetched from\n  a remote is a git URL starting with one of: {}",
        REMOTE_SCHEMES.join(", ")
    ))
}

/// Why `remote` is refused on a dependency that is not a pinned path. One message for `add`
/// and `install`.
pub fn remote_needs_a_pin(remote: &str) -> String {
    format!(
        "remote `{remote}` needs a pinned path dependency\n  a remote is where a pinned commit          is fetched from when the sibling is absent; pin the path with `<path>@<commit>`"
    )
}

/// The repository a pin is read out of: the sibling, or a commit fetched from the declared
/// remote because no sibling is on this machine (#3088).
///
/// Holds the fetched repository until dropped, then removes it.
pub struct Objects {
    path: PathBuf,
    fetched: Option<PathBuf>,
}

impl Objects {
    /// The repository to read, as every reader in this module takes one.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether the commit came from the remote and not from a sibling.
    pub fn fetched(&self) -> bool {
        self.fetched.is_some()
    }
}

impl Drop for Objects {
    fn drop(&mut self) {
        if let Some(dir) = &self.fetched {
            let _ = std::fs::remove_dir_all(dir);
            // `.fetch` itself, when this was the last one in it.
            if let Some(parent) = dir.parent() {
                let _ = std::fs::remove_dir(parent);
            }
        }
    }
}

/// Where `rev` of the dependency `name` is read from.
///
/// The sibling whenever it is on disk: it is what `add` and `update` read, and a development
/// loop must not reach for the network. With no sibling and a `remote`, the commit is fetched
/// into a repository under [`FETCH_DIR`] with its history, which the genesis and an export's
/// last write are read from. With neither there is nothing to read, and the
/// error names the key that would have given it somewhere to fetch from.
///
/// `rev` must be a full object name to be fetched: a remote serves a commit by its name, and
/// an abbreviation or a branch is not a pin.
pub fn objects(
    name: &str,
    sibling: &Path,
    remote: Option<&str>,
    rev: &str,
    tonpa_dir: &Path,
    token: Option<&super::install::Token>,
) -> Result<Objects> {
    if sibling.is_dir() {
        return Ok(Objects {
            path: sibling.to_path_buf(),
            fetched: None,
        });
    }
    let Some(remote) = remote else {
        bail!(
            "no repository at {}\n  a pinned path is read from its sibling; to install it \
             where there is none, such as in CI, declare `remote = \"<git url>\"` beside \
             `rev` in .yidam/tonpa.toml",
            sibling.display()
        );
    };
    if let Some(why) = remote_refusal(remote) {
        bail!("{why}");
    }
    if !is_full_object_name(rev) {
        bail!(
            "`{rev}` is not a full commit name, so it cannot be fetched from {remote}\n               {} is not on this machine; pin the full sha in .yidam/tonpa.toml",
            sibling.display()
        );
    }
    let rel = format!("{FETCH_DIR}/{name}");
    crate::deps::refuse_linked(tonpa_dir, &rel)?;
    let dir = tonpa_dir.join(&rel);
    if dir.exists() {
        // What a killed run left.
        std::fs::remove_dir_all(&dir).with_context(|| format!("clearing {}", dir.display()))?;
    }
    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
    // Made before the fetch, so a failure below removes the directory too.
    let objects = Objects {
        path: dir.clone(),
        fetched: Some(dir.clone()),
    };
    Git::new(&dir)
        .for_scratch()
        .args(["init", "-q"])
        .run()
        .with_context(|| format!("making a repository at {}", dir.display()))?;
    let fetch = Git::new(&dir)
        .for_scratch()
        // A runner has nobody to answer a prompt; a missing credential is an error at once.
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(["fetch", "-q", "--no-tags"])
        .arg(remote)
        .rev(rev);
    with_token(fetch, remote, token)
        .run()
        .with_context(|| format!("fetching {rev} from {remote}"))?;
    Ok(objects)
}

/// What git runs to answer for a credential: the token, read from the variable this process
/// sets on git alone. The script holds no secret, so it can be an argument.
const TOKEN_HELPER: &str = "!f() { test \"$1\" = get && printf \
     'username=x-access-token\\npassword=%s\\n' \"$YIDAM_TONPA_TOKEN\"; }; f";

/// `git`, answering for `remote`'s host with `token` (#3089). Nothing changes without a token,
/// or for a remote that is not `https://`: `ssh://` has its keys and `file://` asks for nothing.
///
/// The helper is set for the remote's scheme, host and port and no other, so a redirect or a
/// submodule elsewhere is not handed the token. The empty value first drops the person's own
/// helpers for that host, which would otherwise be asked before this one and could answer
/// with another account. The user name is the one GitHub documents for a token; a host that
/// takes a token as a password takes any name with it.
fn with_token(git: Git, remote: &str, token: Option<&super::install::Token>) -> Git {
    let (Some(token), Some(origin)) = (token, https_origin(remote)) else {
        return git;
    };
    let key = format!("credential.{origin}.helper");
    git.config(key.clone(), "")
        .config(key, TOKEN_HELPER)
        .env(crate::env::TONPA_TOKEN.name, token.secret())
}

/// `https://host[:port]` of an `https://` remote, without a user name.
fn https_origin(remote: &str) -> Option<String> {
    let url = reqwest::Url::parse(remote).ok()?;
    (url.scheme() == "https").then(|| url.origin().ascii_serialization())
}

/// A whole SHA-1 or SHA-256 object name in hex.
fn is_full_object_name(rev: &str) -> bool {
    matches!(rev.len(), 40 | 64) && rev.bytes().all(|b| b.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::fixture::{git, git_out};

    /// What git is told for `host` by a fetch of `remote` with a token: the answer of
    /// `git credential fill`, which asks the helpers a fetch would ask.
    fn credential_for(remote: &str, host: &str) -> Option<String> {
        let tmp = tempfile::TempDir::new().unwrap();
        let token = super::super::install::token_for(
            &crate::env::Env::of(&[("YIDAM_TONPA_TOKEN", "s3cret")]),
            "up",
        );
        let ask = Git::new(tmp.path())
            .env("GIT_TERMINAL_PROMPT", "0")
            // No helper of this machine's, and no prompt program.
            .config("credential.helper", "")
            .env("GIT_ASKPASS", "")
            .args(["credential", "fill"])
            .stdin(format!("protocol=https\nhost={host}\n\n"));
        let ask = with_token(ask, remote, token.as_ref());
        assert!(
            !ask.argv()
                .iter()
                .any(|a| a.to_string_lossy().contains("s3cret")),
            "the token is an argument: {:?}",
            ask.argv()
        );
        ask.try_run()
    }

    /// The token answers for the remote's own host, as the password of a fixed user name.
    #[test]
    fn a_token_answers_git_for_the_remotes_host() {
        let said = credential_for("https://git.example.invalid/org/up", "git.example.invalid")
            .expect("git was given a credential");
        assert!(said.contains("username=x-access-token"), "{said}");
        assert!(said.contains("password=s3cret"), "{said}");
    }

    /// Another host is not answered for, and neither is a remote that is not `https://`.
    #[test]
    fn a_token_answers_for_no_other_host_and_no_other_transport() {
        let remote = "https://git.example.invalid/org/up";
        assert_eq!(credential_for(remote, "other.example.invalid"), None);
        assert_eq!(credential_for(remote, "git.example.invalid:8443"), None);
        for remote in ["ssh://git@git.example.invalid/org/up", "file:///srv/up"] {
            assert_eq!(
                credential_for(remote, "git.example.invalid"),
                None,
                "{remote}"
            );
        }
    }

    /// A sibling corpus with two commits: `alpha` at the first, `beta` added at the second.
    /// Returns (tempdir, sibling, first sha, second sha).
    fn sibling() -> (tempfile::TempDir, std::path::PathBuf, String, String) {
        let tmp = tempfile::TempDir::new().unwrap();
        let s = tmp.path().join("sibling");
        let corpus = s.join(".yidam/corpus");
        std::fs::create_dir_all(corpus.join("concept")).unwrap();
        std::fs::write(corpus.join("concept.ont.yml"), "name: Concept\n").unwrap();
        std::fs::write(corpus.join("concept/alpha.yml"), "label: Alpha\n").unwrap();
        crate::git::fixture::init(&s);
        git(&s, &["add", "-A"]);
        git(
            &s,
            &["commit", "-q", "--no-gpg-sign", "-m", "genesis: sibling"],
        );
        let first = git_out(&s, &["rev-parse", "HEAD"]).trim().to_string();
        std::fs::write(corpus.join("concept/beta.yml"), "label: Beta\n").unwrap();
        git(&s, &["add", "-A"]);
        git(&s, &["commit", "-q", "--no-gpg-sign", "-m", "add beta"]);
        let second = git_out(&s, &["rev-parse", "HEAD"]).trim().to_string();
        (tmp, s, first, second)
    }

    #[test]
    fn an_abbreviation_resolves_to_the_full_commit() {
        let (_tmp, s, first, _) = sibling();
        assert_eq!(resolve(&s, &first[..8]).unwrap(), first);
        assert!(resolve(&s, "0000000000000000000000000000000000000000").is_err());
    }

    /// The property the pin exists for. An uncommitted edit and a later commit in the sibling
    /// are both invisible to a read at the first commit.
    #[test]
    fn the_corpus_is_read_at_the_commit_and_not_from_the_working_tree() {
        let (_tmp, s, first, _) = sibling();
        std::fs::write(s.join(".yidam/corpus/concept/alpha.yml"), "label: EDITED\n").unwrap();
        let files: std::collections::BTreeMap<_, _> =
            read_corpus_at(&s, &first).unwrap().into_iter().collect();
        assert_eq!(
            files.keys().cloned().collect::<Vec<_>>(),
            vec![
                "concept.ont.yml".to_string(),
                "concept/alpha.yml".to_string()
            ],
            "beta arrived at the second commit"
        );
        assert_eq!(files["concept/alpha.yml"], b"label: Alpha\n");
    }

    /// `git archive` would honour this attribute and drop the file; the pin must not.
    #[test]
    fn an_export_ignore_attribute_does_not_drop_a_file() {
        let (_tmp, s, _, _) = sibling();
        std::fs::write(s.join(".gitattributes"), ".yidam/corpus/** export-ignore\n").unwrap();
        git(&s, &["add", "-A"]);
        git(&s, &["commit", "-q", "--no-gpg-sign", "-m", "attrs"]);
        let head = git_out(&s, &["rev-parse", "HEAD"]).trim().to_string();
        assert_eq!(read_corpus_at(&s, &head).unwrap().len(), 3);
    }

    #[test]
    fn a_commit_with_no_corpus_is_refused() {
        let tmp = tempfile::TempDir::new().unwrap();
        let s = tmp.path().join("s");
        std::fs::create_dir_all(&s).unwrap();
        std::fs::write(s.join("README"), "x\n").unwrap();
        crate::git::fixture::init(&s);
        git(&s, &["add", "-A"]);
        git(
            &s,
            &["commit", "-q", "--no-gpg-sign", "-m", "genesis: empty"],
        );
        let head = git_out(&s, &["rev-parse", "HEAD"]).trim().to_string();
        let err = read_corpus_at(&s, &head).unwrap_err().to_string();
        assert!(err.contains("has no .yidam/corpus/"), "{err}");
    }

    /// Materialised where a fetched bundle unpacks, verified by the digest it was locked
    /// with, and found by the read layer as an installed, pinned dependency.
    #[test]
    fn a_materialised_pin_verifies_and_moving_it_replaces_the_files() {
        let (tmp, s, first, second) = sibling();
        let tonpa = tmp.path().join("consumer/.yidam/tonpa");

        let locked = materialize("sib", "../sibling", &s, &first, None, &tonpa, None).unwrap();
        assert_eq!(locked.rev.as_deref(), Some(first.as_str()));
        assert_eq!(locked.commit.as_deref(), Some(first.as_str()));
        assert!(crate::deps::verify_installed("sib", &tonpa, &locked).unwrap());
        let m = crate::deps::read_manifest(&tonpa.join("sib")).unwrap();
        assert_eq!(m.commit.as_deref(), Some(first.as_str()));
        assert!(m.genesis_hash.is_some());

        // A hand edit to the installed copy is caught.
        std::fs::write(tonpa.join("sib/corpus/concept/alpha.yml"), "label: X\n").unwrap();
        assert!(!crate::deps::verify_installed("sib", &tonpa, &locked).unwrap());

        // Re-materialising at the same commit against the lock restores it.
        let again =
            materialize("sib", "../sibling", &s, &first, None, &tonpa, Some(&locked)).unwrap();
        assert_eq!(again.sha256, locked.sha256);

        // Moving the pin forward brings beta in.
        let moved = materialize("sib", "../sibling", &s, &second, None, &tonpa, None).unwrap();
        assert_ne!(moved.sha256, locked.sha256);
        assert!(tonpa.join("sib/corpus/concept/beta.yml").is_file());

        // …and moving it back takes beta out again, rather than leaving it behind.
        materialize("sib", "../sibling", &s, &first, None, &tonpa, None).unwrap();
        assert!(!tonpa.join("sib/corpus/concept/beta.yml").exists());
    }

    /// A commit whose `.yidam/roles` is `role`, a tree given as `(path, bytes)`. Written object by
    /// object, since `git add` refuses a path with a `.git` in it and a tree may still hold one.
    fn commit_with_roles(s: &Path, files: &[(&str, &str)]) -> String {
        let write = |args: &[&str], stdin: String| {
            let out = Git::new(s).args(args).stdin(stdin.into_bytes()).output();
            let out = out.unwrap();
            assert!(out.status.success(), "{args:?}: {out:?}");
            String::from_utf8(out.stdout).unwrap().trim().to_string()
        };
        fn tree(files: &[(&str, &str)], write: &dyn Fn(&[&str], String) -> String) -> String {
            let mut below = std::collections::BTreeMap::<&str, Vec<(&str, &str)>>::new();
            let mut lines = Vec::new();
            for (path, bytes) in files {
                match path.split_once('/') {
                    Some((dir, rest)) => below.entry(dir).or_default().push((rest, bytes)),
                    None => {
                        let oid = write(&["hash-object", "-w", "--stdin"], bytes.to_string());
                        lines.push(format!("100644 blob {oid}\t{path}\n"));
                    }
                }
            }
            for (dir, files) in below {
                lines.push(format!("040000 tree {}\t{dir}\n", tree(&files, write)));
            }
            write(&["mktree"], lines.concat())
        }
        let corpus = git_out(s, &["rev-parse", "HEAD:.yidam/corpus"]);
        let roles = tree(files, &write);
        let yidam = write(
            &["mktree"],
            format!("040000 tree {corpus}\tcorpus\n040000 tree {roles}\troles\n"),
        );
        let root = write(&["mktree"], format!("040000 tree {yidam}\t.yidam\n"));
        git_out(s, &["commit-tree", "-m", "x", "-p", "HEAD", &root])
    }

    /// A tree git holds may have a git directory in it, by name or by what it holds, and a pin of
    /// one is refused with the installed copy as it was (#2955). The last is one only on a disk
    /// that folds `\u{17f}` to `s` (APFS, NTFS); on any other the pin installs.
    #[test]
    fn a_pin_that_holds_a_git_directory_is_refused_and_the_copy_stays() {
        let (tmp, s, first, _) = sibling();
        let tonpa = tmp.path().join("consumer/.yidam/tonpa");
        std::fs::write(tmp.path().join("\u{17f}"), "").unwrap();
        let folds = tmp.path().join("s").exists();
        let held = |dir: &str, objects: &str, refs: &str| {
            [
                (format!("{dir}/HEAD"), "ref: refs/heads/main\n"),
                (format!("{dir}/config"), "[core]\n\tbare = true\n"),
                (format!("{dir}/{objects}/x"), "x"),
                (format!("{dir}/{refs}/x"), "x"),
            ]
        };
        // By its name alone: what is in it does not make it one.
        let named = |dir: &str| vec![(format!("{dir}/config"), "[core]\n")];
        for (what, files, refused) in [
            ("name", named("evil/.git"), true),
            ("case", named("evil/deep/.GIT"), true),
            ("layout", held("x.git", "objects", "refs").to_vec(), true),
            (
                "disk",
                held("x", "object\u{17f}", "ref\u{17f}").to_vec(),
                folds,
            ),
        ] {
            let files: Vec<_> = files.iter().map(|(p, b)| (p.as_str(), *b)).collect();
            let sha = commit_with_roles(&s, &files);
            let locked =
                materialize("org/sib", "../sibling", &s, &first, None, &tonpa, None).unwrap();
            let pinned = materialize("org/sib", "../sibling", &s, &sha, None, &tonpa, None);
            assert_eq!(pinned.is_err(), refused, "{what}");
            if let Err(e) = pinned {
                assert!(format!("{e:#}").contains("git directory"), "{what}: {e:#}");
                assert!(crate::deps::verify_installed("org/sib", &tonpa, &locked).unwrap());
                assert!(!tonpa.join("org/sib/roles").exists(), "{what}");
                assert_eq!(std::fs::read_dir(&tonpa).unwrap().count(), 1, "{what}");
            }
        }
    }

    /// A copy an earlier release installed may hold a git directory, and the lock it wrote is over
    /// the files of it. It is neither intact nor merely different: what to do is said (#2955).
    #[test]
    fn an_installed_copy_that_holds_a_git_directory_is_named_with_what_to_do() {
        let (tmp, s, first, _) = sibling();
        let tonpa = tmp.path().join("consumer/.yidam/tonpa");
        for dir in ["evil/.git", "x.git"] {
            let files = ["HEAD", "objects/x", "refs/x"].map(|f| format!("{dir}/{f}"));
            let files: Vec<_> = files.iter().map(|f| (f.as_str(), "x")).collect();
            let sha = commit_with_roles(&s, &files);
            let mut locked =
                materialize("sib", "../sibling", &s, &first, None, &tonpa, None).unwrap();
            let roles = read_roles_at(&s, &sha).unwrap();
            for (role, files) in &roles {
                let at = tonpa.join("sib/roles").join(role);
                write_tree(&at, files, "sib", &sha, "role").unwrap();
                let digest = crate::deps::tree_digest(files);
                locked.roles.insert(role.clone(), digest);
            }
            let e = crate::deps::verify_installed("sib", &tonpa, &locked);
            let e = e.map(|same| format!("verified: {same}")).unwrap_err();
            let e = e.to_string();
            assert!(e.contains(&format!("roles/{dir}")), "{e}");
            assert!(e.contains("delete .yidam/tonpa/sib"), "{e}");
            assert!(tonpa.join("sib/roles").join(dir).join("HEAD").is_file());
        }
    }

    /// A tree may name a role `..`, which would put its files beside `roles/`.
    #[test]
    fn a_role_that_is_no_name_is_refused_and_the_copy_stays() {
        let (tmp, s, first, _) = sibling();
        let tonpa = tmp.path().join("consumer/.yidam/tonpa");
        let locked = materialize("sib", "../sibling", &s, &first, None, &tonpa, None).unwrap();
        for role in ["..", "."] {
            let sha = commit_with_roles(&s, &[(&format!("{role}/x"), "x")]);
            let e = materialize("sib", "../sibling", &s, &sha, None, &tonpa, None);
            let e = e.map(|_| "installed").unwrap_err().to_string();
            assert!(e.contains("outside itself"), "{e}");
            assert!(crate::deps::verify_installed("sib", &tonpa, &locked).unwrap());
        }
    }

    /// RFC-0079 §11: a role travels with the pin, hashed on its own. A sibling with no role
    /// locks none, a hand edit to a role is caught, and a lock that hashes it otherwise is
    /// refused before the copy is touched.
    #[test]
    fn a_role_is_materialised_and_locked_per_role() {
        let (tmp, s, first, _) = sibling();
        let tonpa = tmp.path().join("consumer/.yidam/tonpa");
        let plain = materialize("sib", "../sibling", &s, &first, None, &tonpa, None).unwrap();
        assert!(plain.roles.is_empty());
        assert!(!tonpa.join("sib/roles").exists());

        let roles = s.join(".yidam/roles");
        for (rel, body) in [
            ("court/role.toml", "description = \"c\"\n"),
            ("court/fixtures/one.toml", "# one\n"),
            ("zoning/role.toml", "description = \"z\"\n"),
        ] {
            let path = roles.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        }
        git(&s, &["add", "-A"]);
        git(&s, &["commit", "-q", "--no-gpg-sign", "-m", "add roles"]);
        let third = git_out(&s, &["rev-parse", "HEAD"]).trim().to_string();
        assert!(roles_unlocked(
            &s,
            &LockedPackage {
                rev: Some(third.clone()),
                ..plain.clone()
            }
        ));

        let locked = materialize("sib", "../sibling", &s, &third, None, &tonpa, None).unwrap();
        assert_eq!(locked.roles.keys().collect::<Vec<_>>(), ["court", "zoning"]);
        assert!(!roles_unlocked(&s, &locked));
        assert!(tonpa.join("sib/roles/court/fixtures/one.toml").is_file());
        assert!(crate::deps::verify_installed("sib", &tonpa, &locked).unwrap());
        assert!(moved_roles(&tonpa, &locked).unwrap().is_empty());

        std::fs::write(tonpa.join("sib/roles/zoning/role.toml"), "edited\n").unwrap();
        assert!(!crate::deps::verify_installed("sib", &tonpa, &locked).unwrap());
        assert_eq!(moved_roles(&tonpa, &locked).unwrap(), ["zoning"]);

        let mut wrong = locked.clone();
        wrong.roles.insert("court".into(), "deadbeef".into());
        let err = materialize("sib", "../sibling", &s, &third, None, &tonpa, Some(&wrong))
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("role court") && err.contains("does not match tonpa.lock"),
            "{err}"
        );
        assert_eq!(
            std::fs::read_to_string(tonpa.join("sib/roles/zoning/role.toml")).unwrap(),
            "edited\n",
            "the refusal comes before the copy is touched"
        );
    }

    /// Write `files` in the sibling and commit them, `None` removing one.
    fn commit(s: &Path, files: &[(&str, Option<&str>)]) -> String {
        for (rel, body) in files {
            let path = s.join(rel);
            match body {
                Some(body) => {
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    std::fs::write(path, body).unwrap();
                }
                None => std::fs::remove_file(path).unwrap(),
            }
        }
        git(s, &["add", "-A"]);
        git(s, &["commit", "-q", "--no-gpg-sign", "-m", "next"]);
        git_out(s, &["rev-parse", "HEAD"]).trim().to_string()
    }

    const CONFIG: &str = ".yidam/config.toml";
    const PRIVATE: &str = ".yidam/private-paths";
    const BASED: &str = "public_base = \"https://sib.example.org/\"\nnot_a_key_yet = 1\n";

    /// #2568: the base is the one declared at the commit, and a sibling that keeps part of what
    /// a site is built from private has none.
    #[test]
    fn a_base_is_read_at_the_commit_and_a_private_corpus_has_none() {
        let (_tmp, s, _, plain) = sibling();
        assert_eq!(base_at(&s, &plain).unwrap(), None);
        let based = commit(&s, &[(CONFIG, Some(BASED))]);
        let held = Some("https://sib.example.org".to_string());
        assert_eq!(base_at(&s, &based).unwrap(), held);
        // Neither the working tree nor a later commit is what the pin declared.
        std::fs::write(
            s.join(CONFIG),
            "public_base = \"https://moved.example.org\"\n",
        )
        .unwrap();
        std::fs::write(s.join(PRIVATE), ".yidam/corpus\n").unwrap();
        assert_eq!(base_at(&s, &based).unwrap(), held);
        std::fs::write(s.join(CONFIG), BASED).unwrap();

        std::fs::create_dir_all(s.join(".yidam/corpus/secret")).unwrap();
        for (private, usable) in [
            ("# nothing\n", true),
            ("dossier\n", true),
            // Declared before there is anything to protect.
            (".yidam/corpus/secret/\n", true),
            (".yidam/corpus/concept/alpha.yml\n", false),
            (".yidam/corpus/concept\n", false),
            (".yidam\n", false),
            (".yidam/config.toml\n", false),
            // Lines `export` refuses because it cannot apply them.
            (".yidam/corpus/concept/*\n", false),
            ("../elsewhere\n", false),
        ] {
            let sha = commit(
                &s,
                &[
                    (PRIVATE, Some(private)),
                    (".yidam/corpus/secret/README.md", Some("Later.\n")),
                ],
            );
            assert_eq!(
                base_at(&s, &sha).ok(),
                usable.then(|| held.clone()),
                "{private}"
            );
        }
        // The placeholder directory once it holds something.
        let sha = commit(
            &s,
            &[
                (PRIVATE, Some(".yidam/corpus/secret\n")),
                (".yidam/corpus/secret/x.yml", Some("label: X\n")),
            ],
        );
        assert!(base_at(&s, &sha).is_err());
    }

    /// A declaration nobody can read is not "nothing declared", at a commit as on disk.
    #[cfg(unix)]
    #[test]
    fn a_private_paths_that_is_a_link_withholds_the_base() {
        let (_tmp, s, _, _) = sibling();
        std::fs::write(s.join(".yidam/elsewhere"), ".yidam/corpus\n").unwrap();
        std::os::unix::fs::symlink("elsewhere", s.join(PRIVATE)).unwrap();
        let sha = commit(&s, &[(CONFIG, Some(BASED))]);
        assert!(base_at(&s, &sha).is_err());
    }

    /// A sibling below the top of its repository (#2338) is asked for its own base, never for
    /// the one of the corpus above it.
    #[test]
    fn a_sibling_below_its_repository_does_not_take_the_base_above_it() {
        let (_tmp, s, _, _) = sibling();
        let nested = s.join("nested");
        let sha = commit(
            &s,
            &[
                (CONFIG, Some(BASED)),
                ("nested/.yidam/corpus/concept/x.yml", Some("label: X\n")),
            ],
        );
        assert_eq!(base_at(&nested, &sha).unwrap(), None);
        let sha = commit(
            &s,
            &[(
                "nested/.yidam/config.toml",
                Some("public_base = \"https://nested.example.org\"\n"),
            )],
        );
        assert_eq!(
            base_at(&nested, &sha).unwrap().as_deref(),
            Some("https://nested.example.org")
        );
    }

    /// A corpus below the top of its repository, in one that holds another corpus at its top.
    /// Returns (tempdir, nested corpus, sha). `config` is each one's `.yidam/config.toml`.
    fn nested(outer: &str, inner: &str) -> (tempfile::TempDir, std::path::PathBuf, String) {
        let (tmp, s, _, _) = sibling();
        let sha = commit(
            &s,
            &[
                (CONFIG, Some(outer)),
                ("pack.txt", Some("outer\n")),
                ("nested/.yidam/config.toml", Some(inner)),
                ("nested/.yidam/corpus/concept/x.yml", Some("label: X\n")),
                ("nested/pack.txt", Some("inner\n")),
            ],
        );
        (tmp, s.join("nested"), sha)
    }

    const PROJECTED: &str = "[corpus]\nmode = \"projection\"\ngenerated_by = \"gen\"\n";

    /// A `[corpus]` key this binary does not know is explained by the sibling's own pin at the
    /// commit, and by no pin its later commits add (#2592).
    #[test]
    fn a_later_corpus_key_at_the_pin_names_the_release_the_sibling_pinned() {
        let (_tmp, s, _, _) = sibling();
        let config = "[corpus]\na_later_key = 1\n";
        let plain = commit(&s, &[(".yidam/config.toml", Some(config))]);
        let pin = "[yidam]\nrelease = \"cli/v999.0.0\"\n";
        let explained = commit(&s, &[(".yidam.toml", Some(pin))]);
        let said = |sha: &str| format!("{:#}", identity_at(&s, sha).unwrap_err());

        let e = said(&explained);
        assert!(
            e.starts_with("this corpus is pinned to cli/v999.0.0,"),
            "{e}"
        );
        assert!(e.contains("a_later_key") && e.contains(&explained), "{e}");
        let e = said(&plain);
        assert!(e.starts_with("at ") && e.contains("a_later_key"), "{e}");
    }

    /// The corpus above is not this one. Its first commit is shared by every corpus it holds, so
    /// a nested one has no genesis (#792), and its mode says nothing about this one's.
    #[test]
    fn a_nested_corpus_is_not_given_the_identity_of_the_one_above_it() {
        let (_tmp, n, sha) = nested("", "");
        assert_eq!(identity_at(&n, &sha).unwrap(), (None, None, None));
        // The corpus at the top still has its own.
        let (hash, date, id) = identity_at(n.parent().unwrap(), &sha).unwrap();
        assert!(hash.is_some() && date.is_some() && id.is_some());

        // Asked of the outer corpus, each of these answers the other way.
        let (_tmp, n, sha) = nested(PROJECTED, "");
        assert_eq!(identity_at(&n, &sha).unwrap(), (None, None, None));
        let (_tmp, n, sha) = nested("", PROJECTED);
        let err = identity_at(&n, &sha).unwrap_err().to_string();
        assert!(err.contains("nested is a projection at"), "{err}");
    }

    /// An export is named from the corpus's own root, and is computed from its own corpus.
    #[test]
    fn a_nested_corpus_exports_its_own_file_and_not_the_one_above_it() {
        let (_tmp, n, sha) = nested("", "");
        assert_eq!(read_export_at(&n, &sha, "pack.txt").unwrap(), b"inner\n");
        let s = n.parent().unwrap();
        // The outer corpus moves and this one does not, so the export still holds.
        let later = commit(
            s,
            &[(".yidam/corpus/concept/alpha.yml", Some("label: A2\n"))],
        );
        assert!(same_corpus(&n, &sha, &later, "pack.txt").is_ok());
        // And the reverse.
        let own = commit(
            s,
            &[("nested/.yidam/corpus/concept/x.yml", Some("label: X2\n"))],
        );
        assert!(same_corpus(&n, &later, &own, "pack.txt").is_err());
        commit(s, &[("nested/pack.txt", None)]);
        let gone = git_out(s, &["rev-parse", "HEAD"]).trim().to_string();
        assert!(read_export_at(&n, &gone, "pack.txt").is_err());
    }

    #[test]
    fn a_lock_that_disagrees_with_its_commit_is_refused() {
        let (tmp, s, first, _) = sibling();
        let tonpa = tmp.path().join("t");
        let mut wrong = materialize("sib", "../sibling", &s, &first, None, &tonpa, None).unwrap();
        wrong.sha256 = "deadbeef".into();
        let err = materialize("sib", "../sibling", &s, &first, None, &tonpa, Some(&wrong))
            .unwrap_err()
            .to_string();
        assert!(err.contains("does not match tonpa.lock"), "{err}");
    }

    /// A sibling whose pack lands one commit after the corpus it was computed from, as all six
    /// of RFC-0063 §0.2's do, and whose corpus then moves on. Returns (tempdir, sibling,
    /// corpus commit, compute commit, moved commit).
    fn with_export() -> (
        tempfile::TempDir,
        std::path::PathBuf,
        String,
        String,
        String,
    ) {
        let (tmp, s, first, _) = sibling();
        git(&s, &["reset", "-q", "--hard", &first]);
        std::fs::create_dir_all(s.join(".yidam/computed")).unwrap();
        std::fs::write(s.join(".yidam/computed/pack.json"), "{\"v\":1}\n").unwrap();
        git(&s, &["add", "-A"]);
        git(
            &s,
            &["commit", "-q", "--no-gpg-sign", "-m", "compute: pack"],
        );
        let compute = git_out(&s, &["rev-parse", "HEAD"]).trim().to_string();
        std::fs::write(s.join(".yidam/corpus/concept/gamma.yml"), "label: G\n").unwrap();
        git(&s, &["add", "-A"]);
        git(&s, &["commit", "-q", "--no-gpg-sign", "-m", "add gamma"]);
        let moved = git_out(&s, &["rev-parse", "HEAD"]).trim().to_string();
        (tmp, s, first, compute, moved)
    }

    const PACK: &str = ".yidam/computed/pack.json";

    /// Read at the pin, unpacked beside the corpus, locked, and verified by its hash.
    #[test]
    fn an_export_is_read_at_the_pin_unpacked_and_locked() {
        let (tmp, s, _, compute, _) = with_export();
        std::fs::write(s.join(PACK), "{\"v\":\"EDITED\"}\n").unwrap();
        let tonpa = tmp.path().join("t");
        let locked =
            materialize("sib", "../sibling", &s, &compute, Some(PACK), &tonpa, None).unwrap();
        let file = tonpa.join("sib/export/pack.json");
        assert_eq!(
            std::fs::read(&file).unwrap(),
            b"{\"v\":1}\n",
            "never the working tree"
        );
        assert_eq!(locked.export.as_deref(), Some(PACK));
        assert_eq!(
            locked.export_sha256.as_deref(),
            Some(crate::deps::sha256_hex(b"{\"v\":1}\n").as_str())
        );
        assert!(crate::deps::verify_installed("sib", &tonpa, &locked).unwrap());
        std::fs::write(&file, "{}\n").unwrap();
        assert!(!crate::deps::verify_installed("sib", &tonpa, &locked).unwrap());
        std::fs::remove_file(&file).unwrap();
        assert!(!crate::deps::verify_installed("sib", &tonpa, &locked).unwrap());

        let mut edited = locked.clone();
        edited.export_sha256 = Some("deadbeef".into());
        let err = materialize(
            "sib",
            "../sibling",
            &s,
            &compute,
            Some(PACK),
            &tonpa,
            Some(&edited),
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains("does not match tonpa.lock"), "{err}");
    }

    #[test]
    fn a_rev_whose_tree_lacks_the_export_is_refused_naming_both() {
        let (tmp, s, first, _, _) = with_export();
        let err = materialize(
            "sib",
            "../sibling",
            &s,
            &first,
            Some(PACK),
            &tmp.path().join("t"),
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains(PACK) && err.contains(&first), "{err}");
    }

    /// The corpus at `moved` is not the one the pack was computed from: refused, naming the
    /// commit that wrote the export and the commit asked for.
    #[test]
    fn an_export_older_than_the_corpus_at_rev_is_refused() {
        let (tmp, s, _, compute, moved) = with_export();
        let err = materialize(
            "sib",
            "../sibling",
            &s,
            &moved,
            Some(PACK),
            &tmp.path().join("t"),
            None,
        )
        .unwrap_err()
        .to_string();
        assert!(err.contains(&compute) && err.contains(&moved), "{err}");
        assert!(
            !tmp.path().join("t/sib").exists(),
            "refused before anything was written"
        );
    }

    /// `update`'s target, and why it refuses here: HEAD's corpus moved past the last export.
    #[test]
    fn the_last_write_is_found_on_the_history_asked_about() {
        let (_tmp, s, first, compute, moved) = with_export();
        assert_eq!(last_write(&s, &moved, PACK).unwrap(), compute);
        assert!(last_write(&s, &first, PACK).is_err());
        assert!(same_corpus(&s, &compute, &moved, PACK).is_err());
        assert!(
            same_corpus(&s, &compute, &first, PACK).is_ok(),
            "compute touched no corpus"
        );
    }

    /// Two commits with no corpus have equal (absent) trees, and that is not freshness.
    #[test]
    fn a_pin_with_no_corpus_is_refused() {
        let (_tmp, s, _, compute, _) = with_export();
        git(&s, &["rm", "-rq", CORPUS]);
        git(&s, &["commit", "-q", "--no-gpg-sign", "-m", "drop corpus"]);
        let bare = git_out(&s, &["rev-parse", "HEAD"]).trim().to_string();
        let err = same_corpus(&s, &bare, &bare, PACK).unwrap_err().to_string();
        assert!(err.contains("has no"), "{err}");
        assert!(same_corpus(&s, &compute, &compute, PACK).is_ok());
    }

    #[test]
    fn an_export_outside_the_repository_is_refused() {
        let (tmp, s, _, compute, _) = with_export();
        for bad in ["../x.json", "/etc/passwd", "", "./a/../b"] {
            let err = materialize(
                "sib",
                "../sibling",
                &s,
                &compute,
                Some(bad),
                &tmp.path().join("t"),
                None,
            )
            .unwrap_err()
            .to_string();
            assert!(err.contains("not a path inside"), "{bad}: {err}");
        }
    }

    #[test]
    fn a_batch_response_missing_an_object_is_an_error() {
        assert!(parse_batch(b"abc blob 3\nxyz\n", 2).is_err());
        assert_eq!(
            parse_batch(b"abc blob 3\nxyz\ndef blob 0\n\n", 2).unwrap(),
            vec![b"xyz".to_vec(), Vec::new()]
        );
    }
}
