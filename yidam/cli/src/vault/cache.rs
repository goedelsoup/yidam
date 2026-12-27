//! The local cache — machine-wide, content-addressed, and deliberately vault-blind.
//!
//! # Why it is not under `.yidam/`
//!
//! Every other directory this CLI writes belongs to one repository. This one does not, and
//! the reason is the addressing: two corpora that cite the same paper computed the same
//! name for it, so a per-repository cache would store it twice and verify it twice to
//! establish the same fact. The cache is keyed by content, so sharing it across every
//! repository on a machine is safe by construction rather than by convention.
//!
//! It follows the XDG base-directory spec — `$XDG_CACHE_HOME`, else `~/.cache` — because
//! that is where a machine-wide derived artifact belongs on the platforms this runs on, and
//! because it is what a user's existing cache-clearing habits already cover. Losing it
//! costs a re-fetch and nothing else, which is the property RFC-0023 is built to guarantee.
//!
//! # Why it is not partitioned by vault
//!
//! This is the one design decision here worth arguing, because the opposite is intuitive:
//! if artifacts are isolated into separate stores, surely the cache should mirror that.
//!
//! It should not. Bytes are bytes — the same digest in two stores is the same file, and
//! duplicating it locally would buy nothing but disk. Isolation in RFC-0023 is a property
//! of *where bytes may be sent*, which the committed record answers, not of where they
//! happen to sit while being read. Keeping that straight is what stops a cache hit from
//! ever being mistaken for permission: [`Cache::contains`] answers "do I have these bytes",
//! and no caller may read it as "may I upload these bytes".

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};

use super::cas::ContentHash;
use crate::env::{self, Env};

/// Where the cache lives, and the artifacts in it.
#[derive(Debug, Clone)]
pub struct Cache {
    root: PathBuf,
}

/// How a file whose name parses as a digest sits in the cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filing {
    /// Named exactly for its digest, under its digest's shard: an artifact.
    Filed,
    /// Named exactly for its digest, under another shard (#1898).
    Misplaced,
    /// Named for a digest with something more, such as a trailing space (#1928).
    Misnamed,
}

/// What [`Cache::verify`] found for one entry.
#[derive(Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The bytes hash to the name they are filed under.
    Intact,
    /// They do not. The name is the digest that was expected; this is what was found.
    Corrupt { found: ContentHash },
    /// Nothing is filed under that name.
    Absent,
}

/// Where Windows keeps a program's machine-local data, `%LOCALAPPDATA%`, and `None` elsewhere.
fn local_app_data(env: &Env) -> Option<PathBuf> {
    cfg!(windows)
        .then(|| env.path(&env::LOCALAPPDATA))
        .flatten()
}

impl Cache {
    /// A cache rooted at an explicit directory.
    ///
    /// Separate from [`Cache::resolve`] so tests never touch a developer's real cache — and
    /// so the environment logic is testable without setting process-wide variables, which
    /// two tests running in the same process cannot do independently.
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    /// The cache this machine uses, from the environment.
    ///
    /// `env` is passed rather than read for the reason above; production callers hand it
    /// [`Env::process`].
    ///
    /// `YIDAM_CACHE_DIR` wins outright. It exists for the case a shared cache is the wrong
    /// answer — a build agent with a scratch disk, or an operator who wants the bytes on an
    /// encrypted volume — and for tests. Nothing here validates that the path is writable:
    /// a cache that cannot be written reports that at the moment it is written, naming the
    /// path, which is more useful than a check at startup that has to guess what will be
    /// attempted.
    pub fn resolve(env: &Env) -> Result<Self> {
        if let Some(explicit) = env.path(&env::CACHE_DIR) {
            return Ok(Self::at(explicit));
        }
        let base = match env.path(&env::XDG_CACHE_HOME) {
            Some(x) => x,
            None => {
                // Asked before HOME, which a Git Bash window sets and no other window does: one
                // person's two windows would otherwise keep two caches.
                if let Some(local) = local_app_data(env) {
                    return Ok(Self::at(local.join("yidam").join("vault")));
                }
                let home = env.path(&env::HOME).context(
                    "cannot locate a cache directory: neither YIDAM_CACHE_DIR, \
                         XDG_CACHE_HOME nor HOME is set. Set YIDAM_CACHE_DIR to say where \
                         vault artifacts should live.",
                )?;
                home.join(".cache")
            }
        };
        Ok(Self::at(base.join("yidam").join("vault")))
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Where an artifact with this digest sits, whether or not it is there.
    pub fn path_of(&self, hash: &ContentHash) -> PathBuf {
        self.root
            .join("sha256")
            .join(hash.shard())
            .join(hash.as_str())
    }

    /// Whether these bytes are already here.
    ///
    /// **This is not a permission check.** It answers only whether a fetch would be a no-op.
    /// See the module header: a cache hit says nothing about where the bytes may be sent.
    pub fn contains(&self, hash: &ContentHash) -> bool {
        self.path_of(hash).is_file()
    }

    /// File `src` under its digest, and return where it landed.
    ///
    /// The digest is supplied rather than recomputed, because every caller already has one:
    /// it either just hashed the file or is placing bytes a store handed over against the
    /// name that was asked for. Recomputing here would hide the difference between those two
    /// situations, and the second is the one where a mismatch matters.
    ///
    /// **Written through a temporary in the cache directory, then renamed.** Not a system
    /// temp file: `rename` is only atomic within a filesystem, and `/tmp` is routinely a
    /// different one — so a system temp file would silently degrade to copy-then-truncate
    /// and put a half-written artifact under a name that asserts its contents. The temp
    /// carries the process id so two `yidam` processes caching the same artifact cannot
    /// write the same scratch path.
    ///
    /// An artifact already present is left exactly as it is. Content addressing makes that
    /// safe — the bytes under a name are the bytes that name asserts, or `verify` has
    /// something to say — and it makes a re-`put` free rather than a rewrite.
    pub fn put_file(&self, src: &Path, hash: &ContentHash) -> Result<PathBuf> {
        let dest = self.path_of(hash);
        if dest.is_file() {
            return Ok(dest);
        }
        self.write_file(src, hash)
    }

    /// File `src` under its digest over whatever is filed there now, and return where it
    /// landed (#2192).
    ///
    /// For a cached copy [`Cache::verify`] found damaged, which [`Cache::put_file`] would keep.
    /// The caller has hashed `src` against `hash` already. The rename replaces the old file in
    /// one step, so a reader sees the damaged bytes or the right ones, never neither. A hardlink
    /// `materialize` placed keeps the old file's bytes, and its next run replaces that link.
    pub fn replace_file(&self, src: &Path, hash: &ContentHash) -> Result<PathBuf> {
        self.write_file(src, hash)
    }

    /// Copy `src` to a temporary beside its digest's path, then rename it into place.
    fn write_file(&self, src: &Path, hash: &ContentHash) -> Result<PathBuf> {
        let dest = self.path_of(hash);
        #[expect(
            clippy::expect_used,
            reason = "`dest` is `path_of(hash)`, a join under the cache root, so it always has a parent"
        )]
        let dir = dest.parent().expect("cache paths always have a parent");
        std::fs::create_dir_all(dir)
            .with_context(|| format!("creating cache directory {}", dir.display()))?;

        let tmp = dir.join(format!(".{}.{}.part", hash.as_str(), std::process::id()));
        if let Err(e) = std::fs::copy(src, &tmp) {
            // Half a copy, most often of a full disk, which keeping it would leave full.
            let _ = std::fs::remove_file(&tmp);
            return Err(e).with_context(|| {
                format!(
                    "copying {} into the cache at {}",
                    src.display(),
                    tmp.display()
                )
            });
        }
        std::fs::rename(&tmp, &dest).with_context(|| {
            // Leave the temp behind on failure rather than cleaning up: it is evidence, and
            // `gc` sweeps a `.part` file once the process it names has exited.
            format!("moving {} into place at {}", tmp.display(), dest.display())
        })?;
        Ok(dest)
    }

    /// Re-hash one cached artifact and say whether it is still what its name claims.
    pub fn verify(&self, hash: &ContentHash) -> Result<Verdict> {
        let path = self.path_of(hash);
        if !path.is_file() {
            return Ok(Verdict::Absent);
        }
        let found = ContentHash::of_file(&path)?;
        Ok(if &found == hash {
            Verdict::Intact
        } else {
            Verdict::Corrupt { found }
        })
    }

    /// Every artifact the cache holds, in a stable order.
    ///
    /// Sorted, because this feeds a report and a listing whose order moves between machines
    /// is one no golden can pin. Entries that are not well-formed digests are skipped: the
    /// `.part` files above are not artifacts ([`Cache::leftovers`] lists them), and nor is
    /// anything else a person dropped in the directory.
    ///
    /// **Nor is a digest filed under another digest's shard (#1898).** An artifact is the
    /// file at [`Cache::path_of`], the one place every reader looks; a file of the same name
    /// in another shard's directory is one no lookup reaches, so listing it would count a
    /// file that nothing then reads. [`Cache::misplaced`] lists those.
    ///
    /// **Nor is a file whose name only parses as a digest (#1928).** [`ContentHash::parse`]
    /// trims, so `<digest> ` reads as `<digest>`, and its path is not the one
    /// [`Cache::path_of`] names. A name must be exactly the digest it parses to;
    /// [`Cache::misnamed`] lists the rest.
    pub fn entries(&self) -> Result<Vec<ContentHash>> {
        let mut out: Vec<ContentHash> = self
            .digest_files()?
            .into_iter()
            .filter(|(_, _, filing)| *filing == Filing::Filed)
            .map(|(_, h, _)| h)
            .collect();
        out.sort();
        Ok(out)
    }

    /// Every file named exactly for a digest but sitting in another shard's directory, in a
    /// stable order. Not an artifact — see [`Cache::entries`] — and listed so that a caller
    /// can say it is there rather than pass over it in silence.
    pub fn misplaced(&self) -> Result<Vec<PathBuf>> {
        self.filed_as(Filing::Misplaced)
    }

    /// Every file whose name parses as a digest without being exactly that digest, such as
    /// one with a space after it, in whichever shard it sits, in a stable order (#1928). Not
    /// an artifact — see [`Cache::entries`] — and listed for the same reason as
    /// [`Cache::misplaced`].
    pub fn misnamed(&self) -> Result<Vec<PathBuf>> {
        self.filed_as(Filing::Misnamed)
    }

    fn filed_as(&self, want: Filing) -> Result<Vec<PathBuf>> {
        let mut out: Vec<PathBuf> = self
            .digest_files()?
            .into_iter()
            .filter(|(_, _, filing)| *filing == want)
            .map(|(p, _, _)| p)
            .collect();
        out.sort();
        Ok(out)
    }

    /// Every regular file under `sha256/<dir>/` whose name parses as a digest, with that
    /// digest and how it is filed.
    fn digest_files(&self) -> Result<Vec<(PathBuf, ContentHash, Filing)>> {
        let algo = self.root.join("sha256");
        if !algo.is_dir() {
            return Ok(Vec::new());
        }
        let mut out = Vec::new();
        for shard in read_dir_sorted(&algo)? {
            if !shard.is_dir() {
                continue;
            }
            let shard_name = shard
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_owned);
            for entry in read_dir_sorted(&shard)? {
                if !entry.is_file() {
                    continue;
                }
                let Some(name) = entry.file_name().and_then(|n| n.to_str()) else {
                    continue;
                };
                if let Ok(h) = ContentHash::parse(name) {
                    let filing = if name != h.as_str() {
                        Filing::Misnamed
                    } else if shard_name.as_deref() == Some(h.shard()) {
                        Filing::Filed
                    } else {
                        Filing::Misplaced
                    };
                    out.push((entry, h, filing));
                }
            }
        }
        Ok(out)
    }

    /// Every temporary a writer of this cache left here, in a stable order.
    ///
    /// Two writers make them, and both name the file for their own process:
    /// `sha256/<shard>/.<digest>.<pid>.part` (a put or a fetch) and `.<kind>.<pid>.packing`
    /// at the root (`vault push` staging a derived artifact). A name is matched exactly —
    /// a digest filed under its own shard, a derived kind, a pid — and only a regular file
    /// counts, so a person's file, a directory or a symlink is never listed.
    ///
    /// **This lists; it does not judge.** A file listed here may still be being written.
    /// Whether its process is alive is the caller's question, and [`Leftover::pid`] is what
    /// it asks about.
    pub fn leftovers(&self) -> Result<Vec<Leftover>> {
        let mut out = Vec::new();
        if !self.root.is_dir() {
            return Ok(out);
        }
        for path in read_dir_sorted(&self.root)? {
            if let Some(pid) = packing_pid(&path) {
                push_if_file(&mut out, path, pid);
            }
        }
        out.extend(part_files(&self.root)?);
        out.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(out)
    }
}

/// Every `sha256/<shard>/.<digest>.<pid>.part` under `root` that is a regular file, in a
/// stable order. Shared by the cache and a `file://` store, which lay artifacts out alike and
/// whose writers name a temporary alike. Nothing when `root` or `sha256/` is not a directory.
pub(super) fn part_files(root: &Path) -> Result<Vec<Leftover>> {
    let mut out = Vec::new();
    let algo = root.join("sha256");
    if !algo.is_dir() {
        return Ok(out);
    }
    for shard in read_dir_sorted(&algo)? {
        if !shard.is_dir() {
            continue;
        }
        for path in read_dir_sorted(&shard)? {
            if let Some(pid) = part_pid(&path) {
                push_if_file(&mut out, path, pid);
            }
        }
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(out)
}

/// A temporary file a writer left behind in the cache or in a `file://` store — see
/// [`Cache::leftovers`] and [`super::FileStore::temporaries`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Leftover {
    pub path: PathBuf,
    /// The process that wrote it, from its name.
    pub pid: u32,
    pub bytes: u64,
}

/// Only a regular file, asked without following a link: a symlink named like a temporary
/// points at something this cache did not write.
fn push_if_file(out: &mut Vec<Leftover>, path: PathBuf, pid: u32) {
    if let Ok(meta) = std::fs::symlink_metadata(&path) {
        if meta.file_type().is_file() {
            out.push(Leftover {
                path,
                pid,
                bytes: meta.len(),
            });
        }
    }
}

/// The pid in `.<digest>.<pid>.part`, when the digest is filed under its own shard.
fn part_pid(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    let (digest, pid) = name
        .strip_prefix('.')?
        .strip_suffix(".part")?
        .split_once('.')?;
    let hash = ContentHash::parse(digest).ok()?;
    let shard = path.parent()?.file_name()?.to_str()?;
    (hash.shard() == shard).then_some(())?;
    parse_pid(pid)
}

/// The pid in `.<kind>.<pid>.packing`, when the kind is a derived artifact's.
fn packing_pid(path: &Path) -> Option<u32> {
    let name = path.file_name()?.to_str()?;
    let (kind, pid) = name
        .strip_prefix('.')?
        .strip_suffix(".packing")?
        .split_once('.')?;
    super::Derived::parse(kind)?;
    parse_pid(pid)
}

/// Digits only: `str::parse` would also take a leading `+`, which no writer produces.
fn parse_pid(s: &str) -> Option<u32> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn read_dir_sorted(dir: &Path) -> Result<Vec<PathBuf>> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .with_context(|| format!("reading {}", dir.display()))?
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    paths.sort();
    Ok(paths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use tempfile::TempDir;

    fn env(pairs: &[(&str, &str)]) -> Env {
        Env::of(pairs)
    }

    fn file_with(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let p = dir.join(name);
        std::fs::File::create(&p).unwrap().write_all(bytes).unwrap();
        p
    }

    #[test]
    fn an_explicit_cache_directory_outranks_everything() {
        let c = Cache::resolve(&env(&[
            ("YIDAM_CACHE_DIR", "/scratch/vault"),
            ("XDG_CACHE_HOME", "/xdg"),
            ("HOME", "/home/x"),
        ]))
        .unwrap();
        assert_eq!(c.root(), Path::new("/scratch/vault"));
    }

    #[test]
    fn xdg_wins_over_home_and_home_is_the_fallback() {
        let c = Cache::resolve(&env(&[("XDG_CACHE_HOME", "/xdg"), ("HOME", "/home/x")])).unwrap();
        assert_eq!(c.root(), Path::new("/xdg/yidam/vault"));

        let c = Cache::resolve(&env(&[("HOME", "/home/x")])).unwrap();
        assert_eq!(c.root(), Path::new("/home/x/.cache/yidam/vault"));
    }

    /// Windows sets no HOME outside a Git Bash window, which does set one: `%LOCALAPPDATA%`
    /// answers in both, and first, so the two windows share a cache.
    #[test]
    fn local_app_data_wins_over_home_on_windows_and_is_not_read_elsewhere() {
        let both = [("LOCALAPPDATA", "/local"), ("HOME", "/home/x")];
        let c = Cache::resolve(&env(&both)).unwrap();
        let want = match cfg!(windows) {
            true => "/local/yidam/vault",
            false => "/home/x/.cache/yidam/vault",
        };
        assert_eq!(c.root(), Path::new(want));
        assert_eq!(
            Cache::resolve(&env(&both[..1])).is_ok(),
            cfg!(windows),
            "only Windows has a cache with LOCALAPPDATA alone"
        );
    }

    /// An empty variable is not a location. Treating `XDG_CACHE_HOME=""` as a directory
    /// roots the cache at the filesystem root, which is the kind of thing that is noticed
    /// only after it has happened.
    #[test]
    fn an_empty_variable_is_ignored_rather_than_used_as_a_path() {
        let c = Cache::resolve(&env(&[
            ("YIDAM_CACHE_DIR", "  "),
            ("XDG_CACHE_HOME", ""),
            ("HOME", "/home/x"),
        ]))
        .unwrap();
        assert_eq!(c.root(), Path::new("/home/x/.cache/yidam/vault"));
    }

    #[test]
    fn with_nothing_in_the_environment_it_says_what_to_set() {
        let err = Cache::resolve(&env(&[])).unwrap_err().to_string();
        assert!(err.contains("YIDAM_CACHE_DIR"), "{err}");
    }

    #[test]
    fn putting_a_file_files_it_under_its_digest_and_finds_it_again() {
        let tmp = TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let src = file_with(tmp.path(), "doc.pdf", b"hello vault");
        let hash = ContentHash::of_file(&src).unwrap();

        assert!(!cache.contains(&hash));
        let landed = cache.put_file(&src, &hash).unwrap();
        assert!(cache.contains(&hash));
        assert_eq!(landed, cache.path_of(&hash));
        assert!(landed.ends_with(format!("sha256/{}/{hash}", hash.shard())));
        assert_eq!(std::fs::read(&landed).unwrap(), b"hello vault");
    }

    /// A second `put` of bytes already held must not rewrite them, and must not fail.
    #[test]
    fn putting_an_artifact_already_held_is_a_no_op() {
        let tmp = TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let src = file_with(tmp.path(), "a", b"same bytes");
        let hash = ContentHash::of_file(&src).unwrap();

        let first = cache.put_file(&src, &hash).unwrap();
        let mtime = std::fs::metadata(&first).unwrap().modified().unwrap();
        let again = cache.put_file(&src, &hash).unwrap();
        assert_eq!(first, again);
        assert_eq!(
            std::fs::metadata(&again).unwrap().modified().unwrap(),
            mtime
        );
    }

    /// **A replace writes over a damaged copy that a put would keep (#2192).** A hardlink to the
    /// old file keeps the old bytes, because the rename swaps in a new file.
    #[test]
    fn replacing_an_artifact_writes_over_a_damaged_copy_a_put_would_keep() {
        let tmp = TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let src = file_with(tmp.path(), "a", b"right bytes");
        let hash = ContentHash::of_file(&src).unwrap();
        let filed = cache.put_file(&src, &hash).unwrap();
        std::fs::write(&filed, b"wrong bytes").unwrap();
        let link = tmp.path().join("placed");
        std::fs::hard_link(&filed, &link).unwrap();

        cache.put_file(&src, &hash).unwrap();
        assert!(matches!(
            cache.verify(&hash).unwrap(),
            Verdict::Corrupt { .. }
        ));
        let landed = cache.replace_file(&src, &hash).unwrap();
        assert_eq!(landed, filed);
        assert_eq!(cache.verify(&hash).unwrap(), Verdict::Intact);
        assert_eq!(std::fs::read(&link).unwrap(), b"wrong bytes");
        assert!(cache.leftovers().unwrap().is_empty());
    }

    /// No `.part` file may survive a successful put — one left behind would be counted by a
    /// later `gc` as garbage it has to reason about, and by a person as a failed write.
    #[test]
    fn a_successful_put_leaves_no_temporary_behind() {
        let tmp = TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let src = file_with(tmp.path(), "a", b"bytes");
        let hash = ContentHash::of_file(&src).unwrap();
        cache.put_file(&src, &hash).unwrap();

        let dir = cache.path_of(&hash).parent().unwrap().to_path_buf();
        let leftovers: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .map(|e| e.file_name().to_string_lossy().to_string())
            .filter(|n| n.ends_with(".part"))
            .collect();
        assert!(leftovers.is_empty(), "left behind: {leftovers:?}");
    }

    #[test]
    fn verify_distinguishes_intact_absent_and_corrupt() {
        let tmp = TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let src = file_with(tmp.path(), "a", b"original");
        let hash = ContentHash::of_file(&src).unwrap();

        assert_eq!(cache.verify(&hash).unwrap(), Verdict::Absent);
        cache.put_file(&src, &hash).unwrap();
        assert_eq!(cache.verify(&hash).unwrap(), Verdict::Intact);

        // Rot the bytes under a name that asserts them. This is the case the whole design
        // exists to make detectable, so it is asserted on rather than assumed.
        std::fs::write(cache.path_of(&hash), b"tampered").unwrap();
        match cache.verify(&hash).unwrap() {
            Verdict::Corrupt { found } => {
                assert_eq!(found, ContentHash::of_bytes(b"tampered"));
                assert_ne!(found, hash);
            }
            other => panic!("expected corruption, got {other:?}"),
        }
    }

    #[test]
    fn entries_are_sorted_and_skip_what_is_not_an_artifact() {
        let tmp = TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let mut expected = Vec::new();
        for body in [&b"one"[..], b"two", b"three"] {
            let src = file_with(tmp.path(), "x", body);
            let h = ContentHash::of_file(&src).unwrap();
            cache.put_file(&src, &h).unwrap();
            expected.push(h);
        }
        expected.sort();

        // A stray temporary and a stray directory are not artifacts and must not be listed.
        let shard = cache.path_of(&expected[0]).parent().unwrap().to_path_buf();
        std::fs::write(shard.join(".deadbeef.9.part"), b"partial").unwrap();
        std::fs::create_dir_all(shard.join("not-a-file")).unwrap();

        assert_eq!(cache.entries().unwrap(), expected);
    }

    /// **A digest filed under another shard is not an artifact (#1898).** Every lookup reads
    /// [`Cache::path_of`], so a listing that counted the file elsewhere would count a file
    /// nothing reads: once more for a digest also filed correctly, and as an artifact that
    /// "disappeared" for one that is not.
    #[test]
    fn a_digest_filed_under_another_shard_is_misplaced_not_an_artifact() {
        let tmp = TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let src = file_with(tmp.path(), "a", b"filed correctly");
        let filed = ContentHash::of_file(&src).unwrap();
        cache.put_file(&src, &filed).unwrap();
        let stray = ContentHash::of_bytes(b"filed nowhere correctly");

        let wrong = |h: &ContentHash| if h.shard() == "00" { "01" } else { "00" };
        let same_elsewhere = cache
            .root()
            .join("sha256")
            .join(wrong(&filed))
            .join(filed.as_str());
        let other_elsewhere = cache
            .root()
            .join("sha256")
            .join(wrong(&stray))
            .join(stray.as_str());
        for p in [&same_elsewhere, &other_elsewhere] {
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"whatever bytes").unwrap();
        }

        assert_eq!(cache.entries().unwrap(), vec![filed.clone()]);
        let mut expected = vec![same_elsewhere, other_elsewhere];
        expected.sort();
        assert_eq!(cache.misplaced().unwrap(), expected);
        // The correctly filed one is still found where every lookup looks for it.
        assert_eq!(cache.verify(&filed).unwrap(), Verdict::Intact);
        assert_eq!(cache.verify(&stray).unwrap(), Verdict::Absent);
    }

    /// Write `bytes` into `shard` under `name`, and return the path; `None` when the
    /// filesystem refuses the name, so a case a platform cannot stage is skipped.
    fn stage_named(cache: &Cache, shard: &str, name: &str, bytes: &[u8]) -> Option<PathBuf> {
        let dir = cache.root().join("sha256").join(shard);
        std::fs::create_dir_all(&dir).unwrap();
        let at = dir.join(name);
        std::fs::write(&at, bytes).ok()?;
        Some(at)
    }

    /// The cache beside one artifact filed correctly and one file in `stray`'s own shard
    /// named `name`: only the first is an artifact, the second is misnamed and not misplaced,
    /// and `stray` reads as absent where every lookup looks (#1928). Skipped, returning
    /// false, when the filesystem refuses `name`.
    fn only_the_exact_name_is_an_artifact(name: impl Fn(&ContentHash) -> String) -> bool {
        let tmp = TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let src = file_with(tmp.path(), "a", b"filed correctly");
        let filed = ContentHash::of_file(&src).unwrap();
        cache.put_file(&src, &filed).unwrap();
        let stray = ContentHash::of_bytes(b"named with something more");
        let Some(at) = stage_named(
            &cache,
            stray.shard(),
            &name(&stray),
            b"named with something more",
        ) else {
            return false;
        };

        assert_eq!(cache.entries().unwrap(), vec![filed.clone()]);
        assert_eq!(cache.misnamed().unwrap(), vec![at]);
        assert_eq!(cache.misplaced().unwrap(), Vec::<PathBuf>::new());
        assert_eq!(cache.verify(&filed).unwrap(), Verdict::Intact);
        assert_eq!(cache.verify(&stray).unwrap(), Verdict::Absent);
        true
    }

    /// **A name that only parses as a digest is not an artifact (#1928).** `parse` trims, so
    /// `<digest> ` used to be listed as `<digest>`, whose path is not that file's.
    // Windows drops a trailing space from a file name, so this file cannot exist there.
    #[cfg(unix)]
    #[test]
    fn a_digest_with_a_trailing_space_is_misnamed_not_an_artifact() {
        assert!(only_the_exact_name_is_an_artifact(|h| format!("{h} ")));
    }

    #[test]
    fn a_digest_with_a_leading_space_is_misnamed_not_an_artifact() {
        assert!(only_the_exact_name_is_an_artifact(|h| format!(" {h}")));
    }

    /// A tab and a newline are whitespace `parse` trims too. Skipped where the filesystem
    /// refuses the name.
    #[test]
    fn a_digest_with_a_tab_or_a_newline_is_misnamed_not_an_artifact() {
        let names: [fn(&ContentHash) -> String; 3] = [
            |h| format!("{h}\t"),
            |h| format!("\t{h}"),
            |h| format!("{h}\n"),
        ];
        for name in names {
            if !only_the_exact_name_is_an_artifact(name) {
                crate::stderr::log_line!(
                    "skipped: the filesystem refused a name with a tab or a newline"
                );
            }
        }
    }

    /// Misnamed wins over misplaced: a name that is not exactly a digest is not named for one,
    /// whichever shard it sits in, so it is listed once and as misnamed.
    // Windows drops a trailing space from a file name, so this file cannot exist there.
    #[cfg(unix)]
    #[test]
    fn a_misnamed_file_in_another_shard_is_misnamed_not_misplaced() {
        let tmp = TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let stray = ContentHash::of_bytes(b"wrong shard, wrong name");
        let wrong = if stray.shard() == "00" { "01" } else { "00" };
        let at = stage_named(&cache, wrong, &format!("{stray} "), b"x").unwrap();

        assert_eq!(cache.entries().unwrap(), Vec::new());
        assert_eq!(cache.misnamed().unwrap(), vec![at]);
        assert_eq!(cache.misplaced().unwrap(), Vec::<PathBuf>::new());
    }

    #[test]
    fn a_cache_that_does_not_exist_yet_holds_nothing_rather_than_failing() {
        let tmp = TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("never-created"));
        assert_eq!(cache.entries().unwrap(), Vec::new());
        assert_eq!(cache.misplaced().unwrap(), Vec::<PathBuf>::new());
        assert_eq!(cache.leftovers().unwrap(), Vec::new());
    }

    /// **The names the writers produce, and nothing else (#1658).** `gc` deletes what this
    /// lists, so a near miss — a person's file, a short digest, a temporary in the wrong
    /// shard, a directory or a link — must not be listed.
    #[test]
    fn leftovers_are_exactly_the_temporaries_a_writer_names_for_itself() {
        let tmp = TempDir::new().unwrap();
        let cache = Cache::at(tmp.path().join("cache"));
        let src = file_with(tmp.path(), "a", b"an artifact");
        let hash = ContentHash::of_file(&src).unwrap();
        cache.put_file(&src, &hash).unwrap();
        let shard = cache.path_of(&hash).parent().unwrap().to_path_buf();
        let root = cache.root().to_path_buf();

        let part = shard.join(format!(".{hash}.4242.part"));
        std::fs::write(&part, b"partial").unwrap();
        let packing = root.join(".index.77.packing");
        std::fs::write(&packing, b"packed").unwrap();

        // Near misses, each of which must survive a sweep.
        std::fs::write(shard.join(".deadbeef.9.part"), b"short digest").unwrap();
        std::fs::write(shard.join(format!(".{hash}.part")), b"no pid").unwrap();
        std::fs::write(shard.join(format!(".{hash}.+9.part")), b"signed pid").unwrap();
        std::fs::write(shard.join(format!("{hash}.9.part")), b"no dot").unwrap();
        std::fs::write(root.join(".notes.9.packing"), b"not a kind").unwrap();
        std::fs::write(root.join("notes.txt"), b"a person's").unwrap();
        let elsewhere = root.join("sha256").join("00");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::write(elsewhere.join(format!(".{hash}.9.part")), b"wrong shard").unwrap();
        std::fs::create_dir_all(shard.join(format!(".{hash}.10.part"))).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(&src, shard.join(format!(".{hash}.11.part"))).unwrap();

        assert_eq!(
            cache.leftovers().unwrap(),
            vec![
                Leftover {
                    path: packing,
                    pid: 77,
                    bytes: 6
                },
                Leftover {
                    path: part,
                    pid: 4242,
                    bytes: 7
                },
            ]
        );
        // And the artifact itself is still an artifact, not a leftover.
        assert_eq!(cache.entries().unwrap(), vec![hash]);
    }
}
