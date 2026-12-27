//! The backend seam, and the one backend that needs no network.
//!
//! # Why the trait is synchronous
//!
//! The S3 backend is async underneath — `reqwest` is. It is still reached through a
//! synchronous trait, and the runtime is the business of `crate::runtime`, which the backend
//! blocks on and nothing above it knows about.
//!
//! The alternative is an async trait, which would put `tokio` in the signature of every
//! caller and therefore in the ungated half of this module. That half exists precisely so a
//! light build can hash, cache, verify and read a `file://` vault with no network stack
//! compiled in at all; an async seam would spend that for nothing, because every one of these
//! operations is a single command-line invocation rather than something in a loop.
//!
//! # Why `file://` is not a test double
//!
//! It is a shipped backend. A mounted archive, an NFS share, a synced directory — these are
//! real places to keep artifacts, and a corpus that uses one needs no credentials and no
//! transport. That it also happens to make every behavioural test hermetic is a consequence,
//! not the purpose, and it is the reason the tests here exercise production code rather than
//! a mock that can drift from it.

use std::path::{Path, PathBuf};

use anyhow::{bail, Context, Result};

use super::cas::ContentHash;
use super::config::VaultConfig;

/// A place bytes can be kept, addressed by content.
///
/// Deliberately three verbs. A store is not asked to list its artifacts through this trait: every
/// artifact a repository cares about is named by a committed record, so the questions are
/// always about a digest somebody already has. A draft is named by nobody until it lands, so
/// it is kept apart from the artifacts, in an area that is listed: [`Store::drafts`].
///
/// One thing does read a store's contents, and only a store that is a directory:
/// `vault gc` lists the temporaries an interrupted `put` left there, through
/// [`FileStore::temporaries`] (#1704). No other backend is read that way.
pub trait Store {
    /// Where this store is, for a message. Never a credential.
    fn describe(&self) -> String;

    /// Whether the store already holds these bytes.
    fn has(&self, hash: &ContentHash) -> Result<bool>;

    /// Copy the artifact out of the store to `dest`.
    ///
    /// The implementation writes `dest` only on success; a caller finding a file there can
    /// rely on it being complete.
    fn get(&self, hash: &ContentHash, dest: &Path) -> Result<()>;

    /// Copy `src` into the store under `hash`.
    ///
    /// Idempotent: putting bytes the store already holds is a no-op rather than a rewrite.
    fn put(&self, hash: &ContentHash, src: &Path) -> Result<()>;

    /// The store's drafts area, which is the one part of it that can be listed.
    fn drafts(&self) -> &dyn super::Drafts;

    /// What a `PUT` of this artifact would send, for `push --dry-run`.
    ///
    /// `None` where there is nothing to explain — a `file://` store copies a file and has no
    /// request to show. For S3 this is the canonical request, which is the *only* artifact of
    /// a signing bug a person can actually inspect: a server reports a mismatch as a bad
    /// signature and never says which byte it disagreed about.
    fn explain_put(&self, _hash: &ContentHash) -> Option<String> {
        None
    }
}

/// Open the store a vault declares.
///
/// Takes the vault's *name* as well as its config, because credentials are resolved per
/// vault — `YIDAM_VAULT_<NAME>_ACCESS_KEY_ID`, with the ambient `AWS_*` honoured only for
/// `default`. See [`super::creds`] for why that asymmetry is deliberate.
pub fn open(vault: &str, cfg: &VaultConfig, env: &crate::env::Env) -> Result<Box<dyn Store>> {
    let url = cfg.url.trim();
    if let Some(root) = file_store_root(url) {
        return Ok(Box::new(FileStore::new(root?)));
    }
    if relative_file_path(url).is_some() {
        // A config's urls are anchored by `resolve` before any store is opened, so this is a
        // url from a flag. Resolving it against the working directory would be a guess.
        bail!(
            "vault url {url:?} names a directory inside a repository, and none is in reach \
             here.\n  A `file:dir` url is read from `.yidam/config.toml`. Pass an absolute one \
             instead, `file:///mnt/archive/yidam`."
        );
    }
    if url.starts_with("s3://") {
        #[cfg(feature = "vault-s3")]
        return Ok(Box::new(super::s3::S3Store::new(vault, cfg, env)?));
        #[cfg(not(feature = "vault-s3"))]
        let _ = (vault, env);
        #[cfg(not(feature = "vault-s3"))]
        bail!(
            "vault url {url:?} names an S3 store, and this build has no S3 transport.\n  \
             `vault-s3` is in the default feature set, so this is a build compiled without \
             it — `yidam --version` lists what is compiled in. A `file:///…` url works in \
             every build."
        );
    }
    bail!(
        "vault url {url:?} has no scheme this build understands.\n  \
         Supported: `file:///path/to/directory`, `file:dir` for a directory inside the \
         repository, and `s3://bucket/prefix`."
    )
}

/// `url` with a repository-relative `file:` path made absolute against `root`.
///
/// `file:vault` names `<root>/vault`, so a committed config can carry its store into every
/// copy of the repository (#2148). Any other url comes back as it was written.
///
/// The spelling has no slashes after the colon. What follows `file://` is a host, and
/// `file:/path` is one slash short of the absolute form, so neither is read as relative: the
/// first is refused by [`file_store_root`] and the second here. A `..` component is refused
/// too. A path that climbs out of the repository names a different place in every copy,
/// which is the problem this spelling exists to remove.
pub fn anchor(url: &str, root: &Path) -> Result<String> {
    let url = url.trim();
    let Some(rel) = relative_file_path(url) else {
        return Ok(url.to_string());
    };
    if rel.is_empty() {
        bail!(
            "vault url {url:?} names no directory.\n  \
             A repository-relative vault names one, such as `file:vault`."
        );
    }
    if rel.starts_with('/') {
        bail!(
            "vault url {url:?} is neither absolute nor relative.\n  \
             An absolute path takes three slashes, `file:///mnt/archive/yidam`. A directory \
             inside the repository takes none, `file:vault`."
        );
    }
    let rel = percent_decode(rel)?;
    if let Some(why) = crate::paths::foreign_path(&rel) {
        bail!(
            "vault url {url:?} does not name a directory inside the repository: {why}.\n  \
             Write `file:vault`, or an absolute url such as `file:///C:/archive/yidam`."
        );
    }
    let rel = PathBuf::from(rel);
    if rel
        .components()
        .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        bail!(
            "vault url {url:?} climbs out of the repository with `..`.\n  \
             A relative vault url names a directory inside the repository, so that it is the \
             same store in every copy. A store anywhere else takes an absolute url, \
             `file:///mnt/archive/yidam`."
        );
    }
    let abs = std::path::absolute(root.join(&rel))
        .with_context(|| format!("resolving vault url {url:?} against {}", root.display()))?;
    let Some(abs) = abs.to_str() else {
        bail!(
            "vault url {url:?} resolves to {}, which is not UTF-8 and cannot be written as a url",
            abs.display()
        );
    };
    Ok(file_url(Path::new(&abs.replace('%', "%25"))))
}

/// Whether `url` is a `file:dir` url, which only a repository can resolve.
pub fn is_repository_relative(url: &str) -> bool {
    relative_file_path(url).is_some()
}

/// The path of a repository-relative `file:` url, still escaped, or `None` for any other url.
fn relative_file_path(url: &str) -> Option<&str> {
    let url = url.trim();
    if url.starts_with("file://") {
        return None;
    }
    url.strip_prefix("file:")
}

/// The directory a `file://` vault url names, or `None` for a url of any other scheme.
///
/// Reads the url and nothing else: no store is opened and no client is built, so a caller can
/// ask it of every declared vault without reaching one that is not on this filesystem.
pub fn file_store_root(url: &str) -> Option<Result<PathBuf>> {
    let url = url.trim();
    url.strip_prefix("file://")
        .map(|rest| file_url_path(rest, url))
}

/// The filesystem path a `file://` url names.
///
/// Hand-parsed rather than pulled from a URL crate: this module is ungated so that a light
/// build can read a vault, and `url` arrives through `reqwest`, which is not. The subset that
/// matters is small and the failures are worth naming individually — a `file://` url whose
/// path is silently wrong points a whole vault at the wrong directory.
fn file_url_path(rest: &str, whole: &str) -> Result<PathBuf> {
    // `file:///path` leaves `/path`; `file://localhost/path` leaves `localhost/path`.
    let path = match rest.strip_prefix("localhost/") {
        Some(p) => format!("/{p}"),
        None => rest.to_string(),
    };
    if !path.starts_with('/') {
        bail!(
            "vault url {whole:?} is not an absolute path.\n  \
             A `file://` url takes three slashes and an absolute path — \
             `file:///mnt/archive/yidam`. What follows two slashes is a host, and a vault \
             cannot live on one. A directory inside the repository takes no slashes, \
             `file:vault`."
        );
    }
    let path = percent_decode(&path)?;
    Ok(PathBuf::from(crate::paths::from_url_path(&path)))
}

/// `path` as the `file://` url a message prints, with nothing escaped.
pub fn file_url(path: &Path) -> String {
    format!("file://{}", crate::paths::to_url_path(path))
}

/// Decode `%XX` escapes, and only those.
///
/// A path with a space in it is spelled `%20` in a url and there is no reason to refuse one.
/// An invalid escape is an error rather than a literal: `%2` at the end of a path is a typo,
/// and treating it as three characters would build a directory name nobody meant.
fn percent_decode(s: &str) -> Result<String> {
    if !s.contains('%') {
        return Ok(s.to_string());
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            match crate::paths::escaped_byte(&bytes[i + 1..]) {
                Some(b) => {
                    out.push(b);
                    i += 3;
                }
                None => bail!(
                    "vault url has an invalid percent-escape at byte {i}: {:?}",
                    s[i..].chars().take(3).collect::<String>()
                ),
            }
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).context("vault url decodes to invalid UTF-8")
}

/// A store that is a directory.
pub struct FileStore {
    root: PathBuf,
}

impl FileStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    fn path_of(&self, hash: &ContentHash) -> PathBuf {
        self.root
            .join("sha256")
            .join(hash.shard())
            .join(hash.as_str())
    }

    /// Every `.<digest>.<pid>.part` file [`Store::put`] writes in this store, in a stable
    /// order. A put that was killed between its copy and its rename leaves one.
    ///
    /// **This lists; it does not judge.** A file listed here may be a put still running, here or
    /// on another machine sharing the directory, so the pid in its name says nothing a reader
    /// can check. Nothing when the store's directory does not exist.
    pub fn temporaries(&self) -> Result<Vec<super::Leftover>> {
        super::cache::part_files(&self.root)
    }
}

impl Store for FileStore {
    fn describe(&self) -> String {
        file_url(&self.root)
    }

    fn has(&self, hash: &ContentHash) -> Result<bool> {
        Ok(self.path_of(hash).is_file())
    }

    fn get(&self, hash: &ContentHash, dest: &Path) -> Result<()> {
        let src = self.path_of(hash);
        if !src.is_file() {
            bail!("{} does not hold {hash}", self.describe());
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        // Through a temporary beside the destination, for the reason `Cache::put_file` gives:
        // a reader must never find a partial artifact under a name that asserts its contents.
        let tmp = temp_beside(dest, hash);
        std::fs::copy(&src, &tmp)
            .with_context(|| format!("copying {} to {}", src.display(), tmp.display()))?;
        std::fs::rename(&tmp, dest)
            .with_context(|| format!("moving {} into place at {}", tmp.display(), dest.display()))
    }

    fn put(&self, hash: &ContentHash, src: &Path) -> Result<()> {
        let dest = self.path_of(hash);
        if dest.is_file() {
            return Ok(());
        }
        #[expect(
            clippy::expect_used,
            reason = "`dest` is `path_of(hash)`, a join under the store root, so it always has a parent"
        )]
        let dir = dest.parent().expect("store paths always have a parent");
        std::fs::create_dir_all(dir)
            .with_context(|| format!("creating {} in the vault", dir.display()))?;
        let tmp = temp_beside(&dest, hash);
        let written = std::fs::copy(src, &tmp)
            .with_context(|| format!("copying {} into {}", src.display(), self.describe()))
            .and_then(|_| {
                std::fs::rename(&tmp, &dest).with_context(|| {
                    format!("moving {} into place at {}", tmp.display(), dest.display())
                })
            });
        // A failed copy or rename leaves the temporary in a store other machines may read, and
        // nothing else will remove it (#1704). Best effort: the error worth reporting is the
        // one that stopped the put, not a second one from tidying up after it.
        if written.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        written
    }

    fn drafts(&self) -> &dyn super::Drafts {
        self
    }
}

fn temp_beside(dest: &Path, hash: &ContentHash) -> PathBuf {
    let dir = dest.parent().unwrap_or(Path::new("."));
    dir.join(format!(".{}.{}.part", hash.as_str(), std::process::id()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;

    fn cfg(url: &str) -> VaultConfig {
        VaultConfig {
            url: url.to_string(),
            audience: Some("test".into()),
            holds: None,
            region: None,
            endpoint: None,
            path_style: None,
        }
    }

    fn open_err(url: &str) -> String {
        open("default", &cfg(url), &crate::env::Env::default())
            .map(|_| ())
            .expect_err("expected this url to be refused")
            .to_string()
    }

    fn file_with(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let p = dir.join(name);
        std::fs::File::create(&p).unwrap().write_all(bytes).unwrap();
        p
    }

    #[test]
    fn a_file_url_resolves_to_its_directory() {
        for (url, want) in [
            ("file:///mnt/archive/yidam", "/mnt/archive/yidam"),
            ("file://localhost/mnt/archive", "/mnt/archive"),
            ("file:///mnt/My%20Archive", "/mnt/My Archive"),
        ] {
            let store = open("default", &cfg(url), &crate::env::Env::default()).unwrap();
            assert_eq!(store.describe(), format!("file://{want}"), "for {url}");
        }
    }

    /// `file://mnt/archive` is a *host* called `mnt`, not a relative path. Silently treating
    /// it as one would point a vault at a directory nobody named.
    #[test]
    fn a_file_url_with_a_host_is_refused_rather_than_guessed_at() {
        let err = open_err("file://mnt/archive");
        assert!(err.contains("absolute"), "{err}");
        assert!(err.contains("file:///"), "carries the fix: {err}");
    }

    #[test]
    fn an_invalid_percent_escape_is_an_error_rather_than_a_literal() {
        assert!(open_err("file:///mnt/bad%2").contains("percent-escape"));
        assert!(open_err("file:///mnt/bad%zz").contains("percent-escape"));
        // `from_str_radix` takes a sign, so this was the byte 1.
        assert!(open_err("file:///mnt/bad%+1").contains("percent-escape"));
    }

    /// The message quotes the escape, and a slice of three bytes ended inside the character (#2824).
    #[test]
    fn a_percent_escape_cut_short_by_a_multi_byte_character_is_refused() {
        for (url, quoted) in [
            ("file:///mnt/%aé", r#"byte 5: "%aé""#),
            ("file:///mnt/%é/x", r#"byte 5: "%é/""#),
            ("file:///mnt/%日本", r#"byte 5: "%日本""#),
        ] {
            let err = open_err(url);
            assert!(err.contains("percent-escape"), "{url}: {err}");
            assert!(err.contains(quoted), "{url}: {err}");
        }
        let err = anchor("file:%aé", Path::new("/repo")).unwrap_err();
        assert!(err.to_string().contains("percent-escape"), "{err}");
    }

    /// An `s3://` url now resolves to a real store in a build carrying `vault-s3`, so what is
    /// left to distinguish is a *scheme nobody implements* — which must not be reported as
    /// though a feature were missing.
    #[test]
    fn an_unknown_scheme_is_refused_as_unknown() {
        let err = open_err("gopher://nope");
        assert!(err.contains("no scheme this build understands"), "{err}");
        assert!(err.contains("file:///"), "offers what does work: {err}");
    }

    /// An `s3://` url gets past scheme resolution. It may still fail on credentials, which is
    /// a different diagnosis and belongs to `creds`; what matters here is that it is no
    /// longer refused for the scheme.
    ///
    /// Gated, because it asserts what the *transport* does. `vault-s3` is a default feature, so
    /// this passed in every build anything compiled — until `vector-read` (#442) created a
    /// configuration without it and the assumption became visible.
    #[cfg(feature = "vault-s3")]
    #[test]
    fn an_s3_url_is_no_longer_refused_for_its_scheme() {
        let err = open_err("s3://bucket/prefix");
        assert!(
            !err.contains("no scheme this build understands"),
            "resolved by scheme, not refused: {err}"
        );
        assert!(err.contains("credentials"), "{err}");
    }

    /// The other half of the same `cfg`. A build without the transport must say *this build
    /// has no S3 transport* rather than *unknown scheme* — the first is a missing feature and
    /// the second is a typo, and telling someone to check their url when the url is fine costs
    /// an afternoon.
    #[cfg(not(feature = "vault-s3"))]
    #[test]
    fn without_the_transport_an_s3_url_is_refused_as_a_missing_feature() {
        let err = open_err("s3://bucket/prefix");
        assert!(err.contains("no S3 transport"), "{err}");
        assert!(err.contains("vault-s3"), "names the feature: {err}");
        assert!(
            !err.contains("no scheme this build understands"),
            "not a typo diagnosis: {err}"
        );
    }

    #[test]
    fn a_file_store_round_trips_an_artifact_by_its_digest() {
        let tmp = TempDir::new().unwrap();
        let store = FileStore::new(tmp.path().join("vault"));
        let src = file_with(tmp.path(), "doc.pdf", b"the document");
        let hash = ContentHash::of_file(&src).unwrap();

        assert!(!store.has(&hash).unwrap());
        store.put(&hash, &src).unwrap();
        assert!(store.has(&hash).unwrap());

        let out = tmp.path().join("fetched/doc.pdf");
        store.get(&hash, &out).unwrap();
        assert_eq!(std::fs::read(&out).unwrap(), b"the document");
        assert_eq!(ContentHash::of_file(&out).unwrap(), hash);
    }

    #[test]
    fn putting_what_the_store_already_holds_is_a_no_op() {
        let tmp = TempDir::new().unwrap();
        let store = FileStore::new(tmp.path().join("vault"));
        let src = file_with(tmp.path(), "a", b"bytes");
        let hash = ContentHash::of_file(&src).unwrap();

        store.put(&hash, &src).unwrap();
        let at = store.path_of(&hash);
        let mtime = std::fs::metadata(&at).unwrap().modified().unwrap();
        store.put(&hash, &src).unwrap();
        assert_eq!(std::fs::metadata(&at).unwrap().modified().unwrap(), mtime);
    }

    #[test]
    fn getting_what_the_store_does_not_hold_says_so_and_writes_nothing() {
        let tmp = TempDir::new().unwrap();
        let store = FileStore::new(tmp.path().join("vault"));
        let hash = ContentHash::of_bytes(b"never stored");
        let out = tmp.path().join("out");

        let err = store.get(&hash, &out).unwrap_err().to_string();
        assert!(err.contains(hash.as_str()), "{err}");
        assert!(!out.exists(), "a failed get must leave nothing behind");
    }

    /// The store and the cache use the same layout, so bytes are findable by the same key
    /// wherever they sit. A divergence here would be invisible until a pull.
    #[test]
    fn the_store_lays_artifacts_out_the_way_the_cache_does() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("v");
        let store = FileStore::new(&root);
        let cache = super::super::Cache::at(&root);
        let hash = ContentHash::of_bytes(b"anything");
        assert_eq!(store.path_of(&hash), cache.path_of(&hash));
    }

    /// The files in a store's shard directory, by name.
    fn shard_names(store: &FileStore, hash: &ContentHash) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(store.path_of(hash).parent().unwrap())
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }

    /// **A put whose rename fails takes its temporary with it (#1704).** A directory where the
    /// artifact belongs lets the copy succeed and makes the rename fail. The error is the
    /// rename's, as before, and the store holds nothing a later reader would take for a write.
    #[test]
    fn a_put_whose_rename_fails_leaves_no_temporary_in_the_store() {
        let tmp = TempDir::new().unwrap();
        let store = FileStore::new(tmp.path().join("vault"));
        let src = file_with(tmp.path(), "a", b"bytes");
        let hash = ContentHash::of_file(&src).unwrap();
        std::fs::create_dir_all(store.path_of(&hash)).unwrap();

        let err = format!("{:#}", store.put(&hash, &src).unwrap_err());
        assert!(err.contains("moving"), "the rename's error: {err}");
        assert_eq!(shard_names(&store, &hash), vec![hash.as_str().to_string()]);
        assert_eq!(store.temporaries().unwrap(), Vec::new());
    }

    /// `temporaries` lists exactly the name `put` writes: a digest under its own shard and a
    /// pid. A misfiled digest, a `.packing` file, a person's file and a directory are not
    /// listed, and a store whose directory does not exist lists nothing.
    #[test]
    fn a_store_lists_exactly_the_temporaries_a_put_names() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("vault");
        let store = FileStore::new(&root);
        assert_eq!(store.temporaries().unwrap(), Vec::new(), "no directory");

        let digest = "de".to_string() + &"a".repeat(62);
        let part = root.join(format!("sha256/de/.{digest}.42.part"));
        std::fs::create_dir_all(part.parent().unwrap()).unwrap();
        std::fs::write(&part, b"partial").unwrap();
        for other in [
            format!("sha256/ab/.{digest}.42.part"),
            format!("sha256/de/.{digest}.part"),
            "sha256/de/notes.txt".to_string(),
            ".index.42.packing".to_string(),
        ] {
            let p = root.join(other);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"not a put's").unwrap();
        }
        std::fs::create_dir_all(root.join(format!("sha256/de/.{digest}.7.part"))).unwrap();

        let listed = store.temporaries().unwrap();
        assert_eq!(listed.len(), 1, "{listed:?}");
        assert_eq!((&listed[0].path, listed[0].bytes), (&part, 7));
    }

    /// An absolute directory here. `/srv` has no drive on Windows, so it is not absolute there.
    const SRV: &str = if cfg!(windows) { "C:/srv" } else { "/srv" };

    fn srv_url(below: &str) -> String {
        let root = if cfg!(windows) { "/C:/srv" } else { SRV };
        format!("file://{root}/{below}")
    }

    /// `file:vault` names a directory inside the repository, so a committed config carries
    /// its store into every copy (#2148).
    #[test]
    fn a_relative_file_url_is_anchored_at_the_repository() {
        let root = Path::new(SRV).join("corpus");
        let root = root.as_path();
        for (url, want) in [
            ("file:vault", "corpus/vault"),
            ("file:./store/a", "corpus/store/a"),
            ("file:My%20Vault", "corpus/My Vault"),
        ] {
            assert_eq!(anchor(url, root).unwrap(), srv_url(want), "for {url}");
        }
        let store = open(
            "default",
            &cfg(&anchor("file:vault", root).unwrap()),
            &crate::env::Env::default(),
        )
        .unwrap();
        assert_eq!(store.describe(), srv_url("corpus/vault"));
    }

    /// A `%` in the repository's own path survives the trip through a url.
    #[test]
    fn an_anchored_url_escapes_the_repository_path() {
        let at = Path::new(SRV).join("100%real");
        let url = anchor("file:vault", &at).unwrap();
        assert_eq!(url, srv_url("100%25real/vault"));
        let root = file_store_root(&url).unwrap().unwrap();
        assert_eq!(root, at.join("vault"));
    }

    #[test]
    fn every_other_url_is_anchored_as_it_was_written() {
        for url in [
            "file:///mnt/archive",
            "file://localhost/mnt",
            "file://mnt/archive",
            "s3://bucket/prefix",
            "gopher://nope",
        ] {
            assert_eq!(anchor(url, Path::new("/srv/corpus")).unwrap(), url);
        }
    }

    /// `..` would name a different directory in every copy; `file:/x` is one slash short of
    /// absolute and is not guessed at either way.
    #[test]
    fn a_relative_url_that_leaves_the_repository_or_is_half_absolute_is_refused() {
        let root = Path::new("/srv/corpus");
        let err = |u: &str| anchor(u, root).unwrap_err().to_string();
        assert!(
            err("file:../elsewhere").contains("climbs out"),
            "{}",
            err("file:../elsewhere")
        );
        assert!(err("file:vault/../../x").contains("climbs out"));
        assert!(err("file:%2E%2E/x").contains("climbs out"));
        assert!(err("file:/mnt/archive").contains("three slashes"));
        assert!(err("file:").contains("names no directory"));
    }

    /// From a flag there is no repository to resolve against, and the working directory is
    /// not one.
    #[test]
    fn a_relative_url_that_was_not_anchored_is_refused_by_open() {
        let err = open_err("file:vault");
        assert!(err.contains("file:///"), "carries the fix: {err}");
    }

    #[test]
    fn only_a_file_url_names_a_store_directory() {
        let root = file_store_root("file:///mnt/archive").unwrap().unwrap();
        assert_eq!(root, PathBuf::from("/mnt/archive"));
        assert!(file_store_root("file://mnt/archive").unwrap().is_err());
        assert!(file_store_root("ftp://example.invalid/vault").is_none());
        assert!(file_store_root("gopher://nope").is_none());
    }
}
