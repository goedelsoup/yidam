//! What this repository depends on, and where those corpora actually live.
//!
//! Two kinds of dependency, and the difference is where the corpus is read from rather than
//! anything about what it is:
//!
//! - **Fetched** — a `.yiz` bundle downloaded, hashed, locked, and unpacked into
//!   `.yidam/tonpa/<name>/`. Reproducible, pinned, and stale by construction: it is whatever
//!   was published, until someone updates it.
//! - **Path** — a sibling repository read where it sits. Not fetched, not hashed, not
//!   locked, because hashing a working tree that changes under you records nothing. This is
//!   the only form that supports a development loop: an edit in the producer is visible in
//!   the consumer without cutting a release.
//! - **Pinned path** — a sibling repository read **at a commit** (`rev = "<sha>"`, #1466).
//!   The working tree is never consulted: the corpus is written out of the sibling's object
//!   store at that commit into `.yidam/tonpa/<name>/`, the same place a fetched bundle
//!   unpacks to, and locked with the commit as its identity. For a repository that has
//!   siblings and no releases, and still needs a read it can reproduce.
//!
//! This module is **not** behind the `tonpa` feature. That feature buys the network —
//! resolving a source, fetching an archive, writing a lock. Knowing what a repository
//! depends on, and reading it, needs none of that, and a derived repository installs the
//! light build.

use crate::newer::PinAt;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

// ── tonpa.toml ────────────────────────────────────────────────────────────────

#[derive(Debug, Deserialize, Serialize, Default)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TonpaConfig {
    pub package: Option<PackageMeta>,
    #[serde(default)]
    pub dependencies: BTreeMap<String, Dependency>,
    pub index: Option<IndexConfig>,
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PackageMeta {
    pub name: String,
}

#[derive(Debug, Deserialize, Serialize, Clone, Default)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Dependency {
    pub url: Option<String>,
    pub github: Option<String>,
    pub tag: Option<String>,
    pub path: Option<String>,
    /// The commit a `path` dependency is read at (#1466). Meaningless without `path`.
    ///
    /// Additive: a `tonpa.toml` written before it existed has no `rev`, and every path
    /// dependency in it stays what it was — read live from the working tree.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<String>,
    /// One file in the dependency's repository, read at `rev` and unpacked beside the corpus
    /// (RFC-0063 §1). Meaningful on a pinned path only, and refused on any other form.
    ///
    /// Additive, like `rev`. A CLI before #2246 drops it without a word (RFC-0063 §1 "Older
    /// CLIs"); one from #2246 on refuses the file, since this table denies unknown keys.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub export: Option<String>,
    /// A git remote that holds `rev`, for a machine with no sibling at `path` (#3088).
    /// Meaningful on a pinned path only, and refused on any other form.
    ///
    /// `tonpa install` reads the sibling when it is there. When it is not, as on a CI runner
    /// that checked out this repository alone, the commit is fetched from here and held to
    /// the lock like any other. Additive, like `rev`: a CLI before it refuses the file, since
    /// this table denies unknown keys.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remote: Option<String>,
}

impl Dependency {
    /// A path dependency read from the sibling's working tree as it stands: declared, never
    /// installed, never locked.
    ///
    /// Not `path.is_some()`, which is what every site asked before `rev` existed. A pinned
    /// path *is* installed and locked, so every branch that skipped a path dependency because
    /// "there is nothing to install" is wrong about one.
    pub fn is_live_path(&self) -> bool {
        self.path.is_some() && self.rev.is_none()
    }

    /// `(path, rev)` for a path dependency pinned to a commit.
    pub fn pinned_path(&self) -> Option<(&str, &str)> {
        Some((self.path.as_deref()?, self.rev.as_deref()?))
    }
}

/// What a dependency name is, for the refusals [`dependency_name_refusal`] gives.
pub const DEPENDENCY_NAME_RULE: &str = "a dependency name is a directory under .yidam/tonpa/: \
     one or more segments joined by `/` with no backslash, none of them empty, `.` or `..`, \
     or starting with a dot, and the first not being any spelling of `tonpa.lock`";

/// Why `name` cannot name a dependency, or `None` when it can (#1986).
///
/// Every tonpa command joins a dependency's name onto `.yidam/tonpa/`, so a name is a
/// relative path that stays there. `org/up` is one, and installs at `.yidam/tonpa/org/up/`.
/// Refused: an empty name, a backslash anywhere, an absolute name, an empty, `.` or `..`
/// segment, a segment that starts with a dot at any depth (#2000), and `tonpa.lock` in any
/// case as the first segment. A first segment with a dot is tonpa's own (`.swap`, where an
/// update stages). A later one, as in `org/.kept`, is refused too, so a directory starting
/// with a dot is never a dependency's at any depth. The graph reads only the names
/// [`load_lock`] accepts (#1995), so such a name is never read as a dependency, as the refusal
/// says. `/` is the only separator on every platform, so one `tonpa.toml` reads the same
/// everywhere; a drive prefix such as `C:` is refused only on a platform where it is one.
///
/// One check for `tonpa add`, [`load_config`] and [`load_lock`], so a name `add` refuses
/// cannot arrive by hand or by clone instead.
pub fn dependency_name_refusal(name: &str) -> Option<&'static str> {
    if name.is_empty() {
        return Some("it is empty");
    }
    if name.contains('\\') {
        return Some("it has a backslash; `/` is the only separator");
    }
    if name.starts_with('/') {
        return Some("it is absolute");
    }
    for segment in name.split('/') {
        if segment.is_empty() {
            return Some("it has an empty segment");
        }
        if segment == "." || segment == ".." {
            return Some("it has a `.` or `..` segment");
        }
    }
    let first = name.split('/').next().unwrap_or(name);
    if first.starts_with('.') {
        return Some("a name starting with a dot is reserved for tonpa itself");
    }
    if name.split('/').any(|segment| segment.starts_with('.')) {
        return Some(
            "a directory whose name starts with a dot is never read as a dependency, \
             so no segment may start with a dot",
        );
    }
    // Unicode lowercase: U+212A KELVIN SIGN lowercases to `k`, and a case-folding volume
    // folds it too.
    if first.to_lowercase() == "tonpa.lock" {
        return Some("`tonpa.lock`, in any case, is reserved for the lock file");
    }
    if !Path::new(name)
        .components()
        .all(|c| matches!(c, std::path::Component::Normal(_)))
    {
        return Some("it is not a relative path on this platform");
    }
    None
}

/// The `/`-separated segments of a dependency name, each in Unicode lowercase, as two names
/// are compared for sharing a directory (#1994).
///
/// Folded on every platform, not only where the disk folds case, so a `tonpa.toml` that loads
/// on one machine loads on every other. Unicode lowercase is an approximation of a disk's
/// folding rule, not that rule: a volume can fold a pair this keeps apart, or the reverse.
/// Unicode normalization (NFC/NFD) is not compared, so `é` as one code point and as `e` plus
/// a combining accent are two names here, though some volumes store them as one.
fn folded_segments(name: &str) -> impl Iterator<Item = String> + '_ {
    name.split('/').map(str::to_lowercase)
}

/// Whether one of two names installs inside the other's directory (#1991): one is a strict
/// prefix of the other by whole `/`-separated segments, compared after [`folded_segments`].
///
/// `a` and `a/b` overlap, so do `a` and `a/b/c`, and `a` and `A/b`; `a` and `ab` do not, nor
/// `a/b` and `a/c`, nor `Org/x` and `org/y`, nor two names that fold to one. Every command that
/// replaces or deletes `.yidam/tonpa/a/` takes `.yidam/tonpa/a/b/` with it, so two such names
/// cannot both be declared: [`load_config`] and [`load_lock`] refuse a file holding a pair, and
/// `tonpa add` refuses a name that would make one.
pub fn dependency_names_overlap(a: &str, b: &str) -> bool {
    let (mut a, mut b) = (folded_segments(a), folded_segments(b));
    loop {
        match (a.next(), b.next()) {
            (Some(x), Some(y)) if x == y => continue,
            // Diverged, or the same name once folded.
            (Some(_), Some(_)) | (None, None) => return false,
            // One ran out first: it is a strict prefix of the other.
            (Some(_), None) | (None, Some(_)) => return true,
        }
    }
}

/// Whether two names that are not identical are one name after [`folded_segments`] (#1994):
/// `up` and `Up`, `org/up` and `Org/UP`. On a disk that folds case they are one directory, so
/// both are refused where [`dependency_names_overlap`] refuses a pair. A name is never this
/// with itself.
pub fn dependency_names_differ_only_in_case(a: &str, b: &str) -> bool {
    a != b && folded_segments(a).eq(folded_segments(b))
}

/// `Err` naming `file` and the first refused name in `names`, on one line; then, when every
/// name is one, the first pair that shares a directory, in folded order with ties by the exact
/// name, the outer name first.
fn refuse_names<'a>(file: &Path, names: impl IntoIterator<Item = &'a str>) -> anyhow::Result<()> {
    let mut names: Vec<&str> = names.into_iter().collect();
    for name in &names {
        if let Some(why) = dependency_name_refusal(name) {
            anyhow::bail!(
                "{}: dependency name '{name}' is refused: {why}",
                file.display()
            );
        }
    }
    // Sorted by the folded name, a strict prefix comes before every name it is a prefix of,
    // `a` before `A/b` included. An exact sort puts `A/b` first. Ties go by the exact name.
    names.sort_by_cached_key(|name| (name.to_lowercase(), *name));
    for (i, outer) in names.iter().enumerate() {
        for inner in names.iter().skip(i + 1) {
            if dependency_names_differ_only_in_case(outer, inner) {
                anyhow::bail!(
                    "{}: dependency names '{outer}' and '{inner}' differ only in letter case: \
                     on a disk that folds case they install in one directory",
                    file.display()
                );
            }
            if dependency_names_overlap(outer, inner) {
                anyhow::bail!(
                    "{}: dependency names '{outer}' and '{inner}' overlap: '{inner}' installs \
                     inside the directory of '{outer}'",
                    file.display()
                );
            }
        }
    }
    Ok(())
}

#[derive(Debug, Deserialize, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct IndexConfig {
    /// Whether vector retrieval spans the installed dependencies (#2333). On by default.
    ///
    /// Read in two places, so that turning it off does not wait for a rebuild: `yidam embed`
    /// writes no dependency record while it is off and removes the ones an earlier run left,
    /// and the retrieval load ignores the dependency rows of an index that still holds them.
    /// Keyword retrieval spans dependencies either way; that is `serve`'s reading of
    /// `tonpa.toml`, and this key has never governed it.
    #[serde(default = "default_true")]
    pub merge_imported_index: bool,
}

fn default_true() -> bool {
    true
}

/// Whether `root` asks for its dependencies' nodes in the vector index: `[index]
/// merge_imported_index`, `true` when the key, the table or the file is absent.
///
/// A `tonpa.toml` that does not load is [`load_config`]'s error and is carried, as
/// [`resolved`] carries it: answering `true` over a file that could not be read would embed
/// a dependency set the file may have meant to exclude.
pub fn merges_imported_index(root: &Path) -> anyhow::Result<bool> {
    Ok(load_config(&crate::paths::tonpa_config_path(root))?
        .index
        .is_none_or(|index| index.merge_imported_index))
}

/// Read `.yidam/tonpa.toml`, or an empty config when there is none.
///
/// A repository with no dependencies and a repository that has never declared any are the
/// same answer here, deliberately: every caller wants "what does this depend on", and
/// neither is an error.
///
/// **A file that is there and does not parse is an error** (#1616), naming the file and the
/// line and column. It used to take the absent file's branch, so `doctor` said "none
/// declared" and `lint` found nothing over a typo that had dropped every declaration. A
/// caller that degrades on purpose says so with `unwrap_or_default` at its own call site;
/// `doctor`, `lint`, [`resolved`] (#2003), and so every reader of the dependency set, and
/// `due`'s clocks (#2009) do not.
///
/// This is also the loader the `tonpa` subcommands read through: one reading of "what this
/// repository depends on", for the reason [`TonpaConfig`] lives here.
pub fn load_config(path: &Path) -> anyhow::Result<TonpaConfig> {
    use anyhow::Context;
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(TonpaConfig::default()),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    // `<root>/.yidam/tonpa.toml`, so the pin is two directories up.
    let root = path.parent().and_then(Path::parent);
    parse_config(
        path,
        &text,
        &root.map_or(PinAt::Nowhere, |r| PinAt::Disk(r.to_path_buf())),
    )
}

/// [`load_config`] over text already read, such as `tonpa.toml` at a past commit. `path` is
/// what an error names, and `pin` is where the `.yidam.toml` of the same state is, which says whether a
/// key this binary does not know may be a later release's (#2592).
pub(crate) fn parse_config(path: &Path, text: &str, pin: &PinAt) -> anyhow::Result<TonpaConfig> {
    let config: TonpaConfig = toml::from_str(text).map_err(|e| {
        crate::newer::explained(
            anyhow::anyhow!("parsing {}: {}", path.display(), toml_error(text, &e)),
            crate::newer::cause(&e, pin),
        )
    })?;
    crate::tiers::warn_keys(crate::tiers::Kind::Tonpa, text);
    refuse_names(path, config.dependencies.keys().map(String::as_str))?;
    Ok(config)
}

/// A TOML error on one line: `line L, column C: <message>`. The library's own rendering is a
/// multi-line source excerpt, which reads well on a terminal and breaks a `doctor` row.
pub(crate) fn toml_error(text: &str, e: &toml::de::Error) -> String {
    let message = e.message().trim();
    let Some(span) = e.span() else {
        return message.to_string();
    };
    let before = text.get(..span.start).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().unwrap_or(before).chars().count() + 1;
    format!("line {line}, column {column}: {message}")
}

// ── tonpa.lock ────────────────────────────────────────────────────────────────
//
// Here rather than in `cmd/tonpa/config.rs`, for the reason that module already gives about
// `Dependency` and `TonpaConfig`: they lived beside the fetching commands while only the
// fetching commands read them, and moved when a read layer needed them too. `doctor` is now
// that read layer for the lock — it answers "did the corpora arrive" without being able to
// fetch anything — and two definitions of "is this bundle the one we pinned" is exactly the
// drift this repository keeps finding in other people's code.
//
// It also has to be reachable from a build without the `tonpa` feature. `cmd::tonpa` is
// gated on it; `sha2` is not optional, and neither is reading a file, so nothing here needs
// the gate. A binary that cannot fetch a corpus can still say whether one is missing.

/// The format of `tonpa.lock` this binary reads and writes. No lock states it, and one that states
/// none is in it: `record_format.rs` says why (#3287).
pub(crate) const LOCK_FORMAT: u32 = 1;

#[derive(Debug, serde::Deserialize, serde::Serialize, Default)]
pub struct LockFile {
    // TOML [[package]] array-of-tables
    #[serde(default, rename = "package")]
    pub packages: Vec<LockedPackage>,
}

#[derive(Debug, serde::Deserialize, serde::Serialize, Clone, PartialEq, Eq)]
pub struct LockedPackage {
    pub name: String,
    pub url: String,
    pub sha256: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    /// Whether the bundle says that `commit` does not hold its contents (#2900): its manifest's
    /// [`BundleManifest::uncommitted`]. Written only where it is `true`.
    ///
    /// So a lock an older `tonpa` wrote reads as `false`, which is no promise that the tree was
    /// clean. A pinned path is read from a commit, and never has it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub uncommitted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub genesis: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dims: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub nodes: Option<u64>,
    /// Present exactly when this entry pins a path dependency at a commit (#1466): the full
    /// SHA it was materialised from. `url` is then the declared path and `sha256` is
    /// [`corpus_digest`] of what was written, not the hash of an archive — there is no
    /// archive.
    ///
    /// `sha256` stays filled rather than becoming optional, so a CLI from before this field
    /// still parses the lock. It cannot verify the entry (it looks for a `bundle.yiz`), but a
    /// lock it cannot read at all would take every fetched dependency down with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<String>,
    /// The export the dependency declared, as declared, when it declared one (RFC-0063 §1).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub export: Option<String>,
    /// SHA-256 of the export's bytes at `rev`, which [`verify_installed`] re-hashes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub export_sha256: Option<String>,
    /// [`tree_digest`] of each role's files at `rev`, keyed by role name (RFC-0079 §11, Phase
    /// 7). One hash per role, so a drift names the role that moved. Empty, and absent from
    /// the lock, when the dependency has no role or is a fetched bundle, whose archive hash
    /// already covers its `roles/`.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub roles: std::collections::BTreeMap<String, String>,
    /// The base the dependency's own corpus declares at this pin (#2568), as
    /// [`crate::public_base::citable`] holds it. Its nodes are cited under it.
    ///
    /// Absent when it declares none, and from a lock an older `tonpa` wrote.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub public_base: Option<String>,
}

impl LockedPackage {
    /// What a reader reports this entry as: its `commit`, or its `sha256` where it has none.
    ///
    /// `intersect` prints it beside a corpus, and a landed record's package is held to it
    /// (RFC-0079 §11 and the amendment).
    pub fn pin(&self) -> &str {
        self.commit.as_deref().unwrap_or(&self.sha256)
    }
}

/// Where a pinned path's export is unpacked: `<tonpa_dir>/<name>/export/<file name>`.
///
/// `None` for a declared path with no file name (`.`, `..`, `/`), which tonpa refuses before
/// it writes anything, so no lock entry it wrote has one.
pub fn export_file(name: &str, tonpa_dir: &Path, export: &str) -> Option<PathBuf> {
    let file = Path::new(export).file_name()?;
    Some(tonpa_dir.join(name).join("export").join(file))
}

/// Read `tonpa.lock`, or an empty lock when there is none: nothing installed yet.
///
/// **A file that is there and does not parse is an error** naming the file, line and column,
/// on one line, as [`load_config`]'s is (#1657). Three readers used to take the absent
/// file's branch over it, so `doctor` reported every fetched dependency as never pinned and
/// `gather` planned an empty roll call. A caller that degrades on purpose says so with
/// `unwrap_or_default` at its own call site.
///
/// **So is a lock in a later format** (#3287), which says the release to install where the pin of
/// the corpus it is in names one.
pub fn load_lock(path: &Path) -> anyhow::Result<LockFile> {
    use anyhow::Context;
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(LockFile::default()),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    parse_lock(path, &text, &lock_pin(path))
}

/// [`load_lock`]'s refusal of a lock in a later format, and nothing else it refuses. For the
/// reader that goes on without a lock somebody is in the middle of editing (#3287).
pub(crate) fn refuse_later_lock(root: &Path) -> anyhow::Result<()> {
    match load_lock(&crate::paths::tonpa_lock_path(root)) {
        Err(e) if e.is::<crate::record_format::Newer>() => Err(e),
        _ => Ok(()),
    }
}

/// Where the pin of the corpus that holds the lock at `path` is. The lock is
/// `<root>/.yidam/tonpa/tonpa.lock`, whose root may be the empty path.
pub(crate) fn lock_pin(path: &Path) -> crate::newer::PinAt {
    let root = path.ancestors().nth(3).unwrap_or(Path::new(""));
    crate::newer::PinAt::Disk(root.to_path_buf())
}

/// [`load_lock`] over text already read, such as `tonpa.lock` at a past commit. `path` is
/// what an error names, and `pin` is where the corpus's pin is.
pub(crate) fn parse_lock(
    path: &Path,
    text: &str,
    pin: &crate::newer::PinAt,
) -> anyhow::Result<LockFile> {
    crate::record_format::later_toml(&path.display().to_string(), text, LOCK_FORMAT)
        .map_err(|e| crate::newer::explain(e.into(), pin))?;
    let lock: LockFile = toml::from_str(text)
        .map_err(|e| anyhow::anyhow!("parsing {}: {}", path.display(), toml_error(text, &e)))?;
    refuse_names(path, lock.packages.iter().map(|p| p.name.as_str()))?;
    Ok(lock)
}

/// For tests that plant a copy under `.yidam/tonpa/`: the graph reads only what `tonpa.lock`
/// names (#1995), so such a fixture names its copy in the lock as well.
#[cfg(test)]
pub(crate) mod test_lock {
    use std::path::Path;

    /// Add an entry to `root`'s `tonpa.lock` for each of `names` it does not hold yet.
    pub(crate) fn lock(root: &Path, names: &[&str]) {
        let path = crate::paths::tonpa_lock_path(root);
        let mut lock = super::load_lock(&path).unwrap();
        for name in names {
            if lock.packages.iter().all(|p| p.name != *name) {
                lock.packages.push(super::LockedPackage {
                    name: (*name).to_string(),
                    url: format!("http://127.0.0.1:1/{name}.yiz"),
                    sha256: "00".to_string(),
                    commit: None,
                    uncommitted: false,
                    genesis: None,
                    model: None,
                    dims: None,
                    nodes: None,
                    rev: None,
                    export: None,
                    export_sha256: None,
                    roles: Default::default(),
                    public_base: None,
                });
            }
        }
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, toml::to_string(&lock).unwrap()).unwrap();
    }
}

// ── manifest.yml ──────────────────────────────────────────────────────────────

/// The subset of an unpacked bundle's `manifest.yml` that anything here reads.
///
/// Here rather than in `cmd/tonpa/install.rs`, where it used to live, because the readers
/// are on both sides of the `tonpa` feature gate: `install` decodes a manifest it has just
/// extracted, `lint`'s external-citation checks decode one on disk, and `doctor` asks
/// whether an unpacked corpus is the one a path dependency shadows — and only the first of
/// those can fetch anything. There were two decoders of this file before this struct, one
/// per side, and they already disagreed about which fields exist.
///
/// Every field is `Option`, and that is the format's versioning policy rather than caution:
/// adding a field to `manifest.yml` is non-breaking, so a reader compiled today meets
/// bundles written before any given field existed. Absence is a legitimate answer here and
/// never an error.
#[derive(Debug, Default, serde::Deserialize)]
pub struct BundleManifest {
    /// The corpus's domain, as its genesis commit names it. What `serve --bundle` calls the
    /// corpus, since a bundle unpacked into scratch has no genesis commit to read it from.
    pub domain: Option<String>,
    /// Short SHA of the HEAD commit when the bundle was produced. Its *length* is chosen by
    /// git from the producing repository's object count, so it is not comparable across
    /// repositories — RFC-0019 §2 is about exactly that.
    pub commit: Option<String>,
    /// Whether the bundle holds a file that `commit` does not hold as the bundle has it (#2853).
    /// `false` also for a bundle written before the field existed, whose producer did not look.
    #[serde(default, deserialize_with = "only_true")]
    pub uncommitted: bool,
    /// ISO date (YYYY-MM-DD) of the genesis (first) commit.
    pub genesis: Option<String>,
    /// Full SHA of the genesis commit — the one value in the manifest that says *which
    /// corpus this is*. `None` for a bundle produced before the field existed, and for a
    /// tree with no root commit.
    pub genesis_hash: Option<String>,
    /// The name the corpus is published under, twelve characters (RFC-0064 §2.2). `None` for
    /// a bundle produced before the field existed, and for an authored tree with no root
    /// commit; a projection's bundle always carries it, and carries `genesis_hash: null`.
    pub corpus_id: Option<String>,
    /// Name of the fastembed model used to build the vector index, if present.
    pub vector_index_model: Option<String>,
    /// The base the corpus declares for others to cite it under (#2568), as written. A reader
    /// holds it to [`crate::public_base::citable`].
    #[serde(default, deserialize_with = "text_of_any_value")]
    pub public_base: Option<String>,
    /// Number of corpus instance files included in the bundle.
    /// Decoded for forward compatibility; not consumed by any command yet.
    #[allow(dead_code)]
    pub instances: Option<u64>,
}

/// A string as it is, and any other value as its JSON text.
///
/// So that a field somebody else's producer mistyped is refused as the base it is not, and does
/// not cost the manifest every other field.
fn text_of_any_value<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<String>, D::Error> {
    Ok(match serde_json::Value::deserialize(d)? {
        serde_json::Value::Null => None,
        serde_json::Value::String(text) => Some(text),
        other => Some(other.to_string()),
    })
}

/// `true` for that value alone, so that a mistyped field does not cost the manifest the others.
fn only_true<'de, D: serde::Deserializer<'de>>(d: D) -> Result<bool, D::Error> {
    Ok(serde_json::Value::deserialize(d)? == serde_json::Value::Bool(true))
}

/// Whether the bundle `archive` is says it was built over uncommitted edits (#2899).
///
/// The one reading of the mark: what sends a bundle asks this, and so does what installs one
/// (#2908). A bundle is marked where any manifest in it says so, since `yidam bundle` writes one.
///
/// The field alone, whatever else the manifest states: a `bundle_version` this build does not
/// read, or another field of the wrong type, must not make a marked bundle pass for a clean one.
/// `false` for bytes that are no bundle, which carry no mark.
pub(crate) fn says_uncommitted(archive: impl std::io::Read) -> bool {
    #[derive(serde::Deserialize)]
    struct Stated {
        #[serde(default, deserialize_with = "only_true")]
        uncommitted: bool,
    }
    let mut marked = false;
    // An archive that breaks off keeps the mark it gave before it did.
    let _ = each_manifest(archive, |text| {
        marked |= yidam_core::yaml::from_str::<Stated>(text).is_ok_and(|m| m.uncommitted);
        Ok(())
    });
    marked
}

/// The `bundle_version` this build reads, and the one `yidam bundle` writes.
pub(crate) const BUNDLE_VERSION: &str = "1";

/// Why a manifest's `bundle_version` is one this build does not read, if it is.
///
/// Decoded apart from [`BundleManifest`], because a later format may change the type of any
/// other field, and the refusal has to survive that. A manifest that states no version is not
/// refused: every bundle `yidam bundle` has written states one.
fn unknown_version(yaml: &str) -> Option<String> {
    #[derive(serde::Deserialize)]
    struct Stated {
        #[serde(default, deserialize_with = "text_of_any_value")]
        bundle_version: Option<String>,
    }
    let found = yidam_core::yaml::from_str::<Stated>(yaml)
        .ok()?
        .bundle_version?;
    (found != BUNDLE_VERSION).then(|| {
        format!(
            "its manifest.yml says bundle_version {found:?}, and this yidam reads only \
             {BUNDLE_VERSION:?}"
        )
    })
}

/// Whether an archive's entry at `path` unpacks as the manifest, `./manifest.yml` included.
fn is_manifest(path: &Path) -> bool {
    path.components()
        .filter(|c| *c != std::path::Component::CurDir)
        .eq(Path::new("manifest.yml").components())
}

/// `f` of each entry of `archive` that would unpack as the manifest. Bytes that are not UTF-8 are
/// replaced, and cost the manifest nothing else.
fn each_manifest(
    archive: impl std::io::Read,
    mut f: impl FnMut(&str) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    use std::io::Read as _;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(archive));
    for entry in archive.entries()? {
        let entry = entry?;
        if is_manifest(&entry.path()?) {
            let mut buf = Vec::new();
            entry
                .take(crate::archive::MAX_MANIFEST)
                .read_to_end(&mut buf)?;
            f(&String::from_utf8_lossy(&buf))?;
        }
    }
    Ok(())
}

/// Refuse an archive whose manifest states a version this build does not read. Every entry
/// that would unpack as the manifest is asked, since the last one written is the one left.
fn refuse_unknown_version(data: &[u8]) -> anyhow::Result<()> {
    each_manifest(data, |text| match unknown_version(text) {
        Some(why) => anyhow::bail!("the bundle is refused: {why}"),
        None => Ok(()),
    })
}

/// Decode a `manifest.yml` body. A manifest that does not parse decodes as all-absent
/// rather than failing: a bundle whose manifest is unreadable is still a directory of
/// corpus files, and every caller has an answer for a field it did not get.
///
/// The degradation stays; what was missing is that nobody was **told** (#1081). Read
/// [`parse_manifest_reporting`] wherever the difference matters.
pub fn parse_manifest(yaml: &str) -> BundleManifest {
    parse_manifest_reporting(yaml).0
}

/// Decode a `manifest.yml` body, keeping the reason it did not decode.
///
/// The tolerance above is right and the silence was not, and the two are separable because
/// this format's versioning policy is exactly what makes them separable: every field is
/// `Option` so that **absence** is a legitimate answer. An *unreadable* manifest is not
/// absence — it is a bundle that stated its identity and had the statement dropped, and it
/// arrives at the callers as a manifest declaring nothing:
///
/// - `tonpa.lock` records `commit`, `genesis` and `model` from it
///   ([`crate::cmd::tonpa::install::install_package`]), so the pin for a just-fetched bundle
///   reads as a bundle that never said which corpus it was.
/// - [`shadowed`] compares `genesis_hash` against a sibling checkout's and is documented to
///   stay silent when either side is unknown — so an unreadable manifest reads as
///   *deliberately* unknown, and the check that exists to catch two corpora under one name
///   stops asking.
/// - `lint`'s external-citation checks read `commit` as the pin, and absent means unpinned.
pub fn parse_manifest_reporting(yaml: &str) -> (BundleManifest, Option<String>) {
    // A copy already unpacked under an unknown version is read as declaring nothing.
    if let Some(why) = unknown_version(yaml) {
        return (BundleManifest::default(), Some(why));
    }
    match yidam_core::yaml::from_str(yaml) {
        Ok(m) => (m, None),
        Err(e) => (BundleManifest::default(), Some(e.to_string())),
    }
}

/// Read `<dir>/manifest.yml`. `None` when there is no manifest there at all, which is what
/// distinguishes "not an unpacked bundle" from "an unpacked bundle that says little".
pub fn read_manifest(dir: &Path) -> Option<BundleManifest> {
    read_manifest_reporting(dir).map(|(m, _)| m)
}

/// Read `<dir>/manifest.yml`, keeping the reason it did not decode. See
/// [`parse_manifest_reporting`].
///
/// The `Option` still answers only "is there a manifest here", which is the question
/// [`read_manifest`]'s callers ask. A present-but-unreadable manifest is `Some` with a reason:
/// it *is* an unpacked bundle, and reporting it as not one would swap one wrong answer for
/// another.
pub fn read_manifest_reporting(dir: &Path) -> Option<(BundleManifest, Option<String>)> {
    std::fs::read_to_string(dir.join("manifest.yml"))
        .ok()
        .map(|text| parse_manifest_reporting(&text))
}

/// Every declared dependency with an unpacked `manifest.yml` that does not parse, by name.
///
/// Shaped like [`shadowed`] and read by the same `doctor` check, for the reason that one is:
/// the walk over declarations and the unpacked tree belongs beside the declarations, and
/// `doctor` should be asking the question rather than implementing it.
///
/// Only dependencies this repository *declares*. A directory under `.yidam/tonpa/` that
/// `tonpa.lock` does not name is not read by the graph (#1995), and one `tonpa.toml` does not
/// declare is a leftover: reporting it would be a finding about that, not about this corpus.
///
/// `config` is the caller's loaded `tonpa.toml`. `doctor`'s check fails on a file that does not
/// load before it asks this, and handing over the one it loaded is what makes that order the
/// only one there is (#2009).
pub fn unreadable_manifests(root: &Path, config: &TonpaConfig) -> Vec<(String, String)> {
    let tonpa_dir = crate::paths::tonpa_dir(root);
    let mut out: Vec<(String, String)> = config
        .dependencies
        .keys()
        .filter_map(|name| {
            let why = read_manifest_reporting(&tonpa_dir.join(name))?.1?;
            Some((name.clone(), why))
        })
        .collect();
    out.sort();
    out
}

/// Lowercase hex SHA-256 of bytes in memory, the crate's one such digest (#1867). A lock's
/// hash, a receipt's fields and a vault key are all written in it, so a change moves them all.
pub fn sha256_hex(data: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    hex::encode(Sha256::digest(data))
}

/// The content identity of a corpus tree, for a pinned path dependency (#1466).
///
/// SHA-256 over every file, sorted by its `/`-separated path relative to the corpus
/// directory, each framed as `<path> NUL <length> NUL <bytes>`. The framing is what keeps two
/// different trees from concatenating to one stream.
///
/// Defined over **content**, not over an archive, and that is the reason it exists rather
/// than reusing [`sha256_hex`] on a tarball: a tar or a gzip stream is a function of the
/// library that wrote it as well as of the files, so a dependency bump could move every pin
/// in every lock without one byte of any corpus changing. This is computable the same way
/// from git's blobs at materialisation and from the disk at verification, and nothing else
/// goes into it.
pub fn tree_digest(entries: &[(String, Vec<u8>)]) -> String {
    use sha2::{Digest, Sha256};
    let mut sorted: Vec<&(String, Vec<u8>)> = entries.iter().collect();
    sorted.sort_by(|a, b| a.0.as_bytes().cmp(b.0.as_bytes()));
    let mut h = Sha256::new();
    for (path, bytes) in sorted {
        h.update(path.as_bytes());
        h.update([0u8]);
        h.update(bytes.len().to_string().as_bytes());
        h.update([0u8]);
        h.update(bytes);
    }
    hex::encode(h.finalize())
}

/// [`tree_digest`] of the files under `dir`, as they are on disk: [`committed_entries`].
pub fn corpus_digest(dir: &Path) -> anyhow::Result<String> {
    Ok(tree_digest(&committed_entries(dir)?))
}

/// [`tree_digest`] of each role under `<dir>/<role>/`, keyed by role name: what
/// [`LockedPackage::roles`] records. Empty when `dir` is absent. A file directly under `dir`
/// belongs to no role and is not counted.
pub fn roles_digests(dir: &Path) -> anyhow::Result<std::collections::BTreeMap<String, String>> {
    use anyhow::Context;
    let mut out = std::collections::BTreeMap::new();
    if !dir.is_dir() {
        return Ok(out);
    }
    for e in std::fs::read_dir(dir).with_context(|| format!("reading {}", dir.display()))? {
        let e = e.with_context(|| format!("reading {}", dir.display()))?;
        if e.file_type()?.is_dir() && !crate::walk::is_git_name(&e.file_name()) {
            let role = e.file_name().to_string_lossy().into_owned();
            out.insert(role, tree_digest(&committed_entries(&e.path())?));
        }
    }
    Ok(out)
}

/// Every file under `dir` as `(path relative to dir, bytes)`, `/`-separated, as [`tree_files`]
/// lists them.
pub fn tree_entries(dir: &Path) -> anyhow::Result<Vec<(String, Vec<u8>)>> {
    tree_entries_if(dir, |_| true)
}

/// [`tree_entries`] of the files whose path `keep` accepts. No other is read.
pub(crate) fn tree_entries_if(
    dir: &Path,
    keep: impl Fn(&str) -> bool,
) -> anyhow::Result<Vec<(String, Vec<u8>)>> {
    let mut files = tree_files(dir)?;
    files.retain(|(rel, _)| keep(rel));
    read_files(files)
}

/// [`tree_entries`] for a digest that is held to one taken from git's tree. A bare repository's
/// files are left in: git commits them as it does any others, so they are in the tree.
pub(crate) fn committed_entries(dir: &Path) -> anyhow::Result<Vec<(String, Vec<u8>)>> {
    read_files(files_below(dir, crate::walk::not_named_git)?)
}

/// The bytes of each file a listing names. One that is gone by now is an error: it was part of
/// the tree, and what is read without it is neither the tree before nor the tree after.
fn read_files(files: Vec<(String, PathBuf)>) -> anyhow::Result<Vec<(String, Vec<u8>)>> {
    use anyhow::Context;
    files
        .into_iter()
        .map(|(rel, path)| {
            let bytes =
                std::fs::read(&path).with_context(|| format!("reading {}", path.display()))?;
            Ok((rel, bytes))
        })
        .collect()
}

/// Every file under `dir`: its `/`-joined path below it, and where it is. A nested git
/// directory is not part of the tree, and is not entered: see [`crate::walk::not_git`]. No link
/// below `dir` is followed. `dir` itself may be one, as a corpus may keep its roles elsewhere.
fn tree_files(dir: &Path) -> anyhow::Result<Vec<(String, PathBuf)>> {
    files_below(dir, crate::walk::not_git)
}

fn files_below(
    dir: &Path,
    enter: fn(&walkdir::DirEntry) -> bool,
) -> anyhow::Result<Vec<(String, PathBuf)>> {
    use anyhow::Context;
    let mut files = Vec::new();
    for e in walkdir::WalkDir::new(dir).into_iter().filter_entry(enter) {
        let e = e.with_context(|| format!("walking {}", dir.display()))?;
        if !e.file_type().is_file() {
            continue;
        }
        let rel = e
            .path()
            .strip_prefix(dir)
            .with_context(|| format!("{} is not under {}", e.path().display(), dir.display()))?
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join("/");
        files.push((rel, e.into_path()));
    }
    Ok(files)
}

/// The file whose existence says an entry was installed at all: the cached `bundle.yiz` for
/// a fetched dependency, the materialised `corpus/` for a pinned path. What a caller that
/// cannot install looks at to tell "absent" from "different" — see [`verify_installed`].
pub fn installed_marker(name: &str, tonpa_dir: &Path, locked: &LockedPackage) -> PathBuf {
    if locked.rev.is_some() {
        tonpa_dir.join(name).join("corpus")
    } else {
        tonpa_dir.join(name).join("bundle.yiz")
    }
}

/// Is the bundle unpacked at `<tonpa_dir>/<name>/` the one `tonpa.lock` pins?
///
/// `false` for both "not there" and "there but different", because the caller that fetches
/// treats them the same — it re-fetches at the pinned hash either way. A caller that cannot
/// fetch has to tell them apart itself; [`installed_marker`] is where it looks.
///
/// A fetched bundle is its archive's hash, and then its unpacked `corpus/` and `roles/`
/// against the archive's entries, since those trees are what every reader reads. A pinned
/// path dependency has no archive, so its entry is checked by [`corpus_digest`] over the
/// materialised tree instead.
///
/// A copy that holds a git directory is an error, [`git_dir_installed`]'s, whatever its hashes:
/// installing over it would delete what somebody may have put there, so it is left to them.
pub fn verify_installed(
    name: &str,
    tonpa_dir: &Path,
    locked: &LockedPackage,
) -> anyhow::Result<bool> {
    let marker = installed_marker(name, tonpa_dir, locked);
    if !marker.exists() {
        return Ok(false);
    }
    if let Some(why) = git_dir_installed(name, tonpa_dir, locked) {
        anyhow::bail!(why);
    }
    if locked.rev.is_some() {
        if corpus_digest(&marker)? != locked.sha256 {
            return Ok(false);
        }
        // So are its roles (RFC-0079 §11): a missing, extra or edited role is not the pin.
        if roles_digests(&tonpa_dir.join(name).join("roles"))? != locked.roles {
            return Ok(false);
        }
        // The export is part of the pin: an entry that locked one is installed only when the
        // file is there with the bytes it was locked with.
        return match (&locked.export, &locked.export_sha256) {
            (Some(export), Some(want)) => {
                let Some(file) = export_file(name, tonpa_dir, export) else {
                    return Ok(false);
                };
                Ok(std::fs::read(&file).is_ok_and(|b| sha256_hex(&b) == *want))
            }
            _ => Ok(true),
        };
    }
    let data = std::fs::read(&marker)?;
    if sha256_hex(&data) != locked.sha256 {
        return Ok(false);
    }
    // The archive is what was pinned, but every reader reads the copy unpacked beside it
    // (#2294): its `corpus/` and `roles/` are the pin only when they hold the archive's
    // entries under them, byte for byte, and nothing else.
    unpacked_matches_archive(&data, &tonpa_dir.join(name))
}

/// What to say of an installed copy that holds a git directory, or `None` for one that does not. An
/// earlier release could install one (#2955). For a caller that takes an error of
/// [`verify_installed`] for a copy that is merely different.
///
/// A `.git` file is not one: a submodule has it, it holds nothing of git's, and an intact copy of
/// an older bundle may have one.
///
/// Of a fetched copy only the git directory is to be deleted. The copy matches its archive without
/// it, and the `bundle.yiz` beside it may be the last there is of the locked bytes, where its
/// address now serves a later release. A pinned copy is made again from the sibling.
pub fn git_dir_installed(name: &str, tonpa_dir: &Path, locked: &LockedPackage) -> Option<String> {
    let copy = tonpa_dir.join(name);
    let at = git_dirs_on_disk(&copy)
        .find(|e| !e.file_type().is_file())?
        .into_path();
    let rel = crate::paths::rel_to(&copy, &at);
    let what = match locked.rev {
        Some(_) => format!(
            "delete .yidam/tonpa/{name} and run `yidam tonpa install`; a commit that holds one is \
             refused, so pin one that does not"
        ),
        None if at == copy => format!("delete .yidam/tonpa/{name} and run `yidam tonpa install`"),
        None => format!("delete .yidam/tonpa/{name}/{rel} and leave the rest"),
    };
    Some(format!(
        "the installed copy holds a git directory at {rel}; {what}"
    ))
}

/// The trees under a fetched bundle that readers read in place of its archive.
const UNPACKED_TREES: [&str; 2] = ["corpus", "roles"];

/// Do `<dir>/corpus/` and `<dir>/roles/` hold exactly the archive's entries under them?
///
/// Compared by digest, one file at a time, so neither side is held in memory. A nested git
/// directory is on neither side: an archive an earlier release built may hold one, and neither
/// [`tree_files`] lists it nor [`extract_bundle`] writes it.
fn unpacked_matches_archive(archive: &[u8], dir: &Path) -> anyhow::Result<bool> {
    crate::archive::check(archive)?;
    let git = GitEntries::of(archive)?;
    let mut want = std::collections::BTreeMap::new();
    let gz = flate2::read::GzDecoder::new(std::io::Cursor::new(archive));
    let mut tar = tar::Archive::new(gz);
    for entry in tar.entries()? {
        let mut entry = entry?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let parts = entry_parts(&entry.path()?);
        let rel = parts.join("/");
        if !UNPACKED_TREES
            .iter()
            .any(|t| rel.strip_prefix(t).is_some_and(|r| r.starts_with('/')))
            || git.hold(&parts)
        {
            continue;
        }
        want.insert(rel, digest(&mut entry)?);
    }
    let mut have = std::collections::BTreeMap::new();
    for tree in UNPACKED_TREES {
        let root = dir.join(tree);
        if !root.is_dir() {
            continue;
        }
        for (rel, path) in tree_files(&root)? {
            have.insert(
                format!("{tree}/{rel}"),
                digest(&mut std::fs::File::open(path)?)?,
            );
        }
    }
    Ok(have == want)
}

/// The plain components of an archive entry's path, so `./corpus/a.yml` is `corpus`, `a.yml`.
fn entry_parts(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|c| match c {
            std::path::Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
            _ => None,
        })
        .collect()
}

/// The longest path of an entry that is looked at. No filesystem here creates a longer one.
const MAX_ENTRY_PATH: usize = 4096;

/// The git directories an archive holds, as [`crate::walk::is_git_dir`] would find them in what
/// it unpacks to.
struct GitEntries {
    /// Those that are one by what they hold, in lower case: the name a reader's filesystem gives
    /// an entry may ignore its case.
    laid_out: std::collections::BTreeSet<String>,
}

impl GitEntries {
    /// Two readings, so that what is kept is one path for each `HEAD` and not one for each
    /// directory every entry is in. The second is made only where there is a `HEAD`.
    fn of(archive: &[u8]) -> anyhow::Result<Self> {
        Self::among(|f| each_path(archive, f))
    }

    /// Of the paths `each` gives to what it is passed, joined by `/` and in lower case.
    fn among(each: impl Fn(&mut dyn FnMut(&str)) -> anyhow::Result<()>) -> anyhow::Result<Self> {
        let mut heads = std::collections::BTreeMap::<String, Vec<&'static str>>::new();
        each(&mut |path| {
            let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
            if name == "head" {
                heads.entry(dir.to_string()).or_default();
            }
        })?;
        if !heads.is_empty() {
            each(&mut |path| {
                let mut at = 0;
                for part in path.split('/') {
                    let kind = ["objects", "refs", "packed-refs", "commondir"]
                        .into_iter()
                        .find(|k| *k == part);
                    if let Some(kind) = kind {
                        if let Some(held) = heads.get_mut(&path[..at.max(1) - 1]) {
                            if !held.contains(&kind) {
                                held.push(kind);
                            }
                        }
                    }
                    at += part.len() + 1;
                }
            })?;
        }
        heads.retain(|_, held| {
            crate::walk::is_git_layout(|name| name == "HEAD" || held.contains(&name))
        });
        Ok(Self {
            laid_out: heads.into_keys().collect(),
        })
    }

    /// Whether the bundle's own top directory would be one.
    fn at_the_top(&self) -> bool {
        self.laid_out.contains("")
    }

    /// Whether the entry at `parts` is a `.git`, or is in a git directory below the top.
    fn hold(&self, parts: &[String]) -> bool {
        if parts.iter().any(|p| crate::walk::is_git_name(p.as_ref())) {
            return true;
        }
        if self.laid_out.is_empty() {
            return false;
        }
        let path = parts.join("/").to_ascii_lowercase();
        path.match_indices('/')
            .any(|(at, _)| self.laid_out.contains(&path[..at]))
    }
}

/// The first of `paths`, `/`-joined, that a git directory among them holds.
#[cfg(feature = "tonpa")]
pub(crate) fn first_in_git_dir(paths: &[String]) -> anyhow::Result<Option<&String>> {
    let git = GitEntries::among(|f| {
        paths.iter().for_each(|p| f(&p.to_ascii_lowercase()));
        Ok(())
    })?;
    Ok(paths
        .iter()
        .find(|p| git.hold(&p.split('/').map(str::to_string).collect::<Vec<_>>())))
}

/// `f` of each entry's path, its plain components joined by `/` and in lower case.
fn each_path(archive: &[u8], f: &mut dyn FnMut(&str)) -> anyhow::Result<()> {
    let gz = flate2::read::GzDecoder::new(std::io::Cursor::new(archive));
    for entry in tar::Archive::new(gz).entries()? {
        let entry = entry?;
        let len = entry.path_bytes().len();
        if len > MAX_ENTRY_PATH {
            anyhow::bail!(
                "the bundle has an entry with a {len}-byte path; the most allowed is \
                 {MAX_ENTRY_PATH}"
            );
        }
        f(&entry_parts(&entry.path()?).join("/").to_ascii_lowercase());
    }
    Ok(())
}

/// The SHA-256 of everything `r` holds, read in pieces.
fn digest(r: &mut impl std::io::Read) -> std::io::Result<[u8; 32]> {
    use sha2::Digest;
    let mut h = sha2::Sha256::new();
    let mut buf = [0; 8192];
    loop {
        match r.read(&mut buf)? {
            0 => return Ok(h.finalize().into()),
            n => h.update(&buf[..n]),
        }
    }
}

/// The sibling repository and locked commit `query --dependency <name>` reads (RFC-0063 §2).
///
/// Exactly `--root <path> --at <rev>`, with both taken from `tonpa.toml` and the lock, so the
/// read is `--at`'s and nothing here reads a corpus. What is here is every reason the step
/// from a name to that pair does not exist, each refused with what to do instead.
pub fn pinned_dependency(root: &Path, name: &str) -> anyhow::Result<(PathBuf, String)> {
    use anyhow::bail;
    let config = load_config(&crate::paths::tonpa_config_path(root))?;
    let Some(dep) = config.dependencies.get(name) else {
        bail!("no dependency named '{name}' in .yidam/tonpa.toml");
    };
    if let (true, Some(rel)) = (dep.is_live_path(), &dep.path) {
        bail!(
            "'{name}' is an unpinned path dependency, read from its working tree\n  \
             it has no commit to read at; query it with `--root {}`",
            crate::worktree::sibling(root, rel).display()
        );
    }
    let Some((rel, rev)) = dep.pinned_path() else {
        bail!(
            "'{name}' is a fetched dependency\n  its bundle has no git history to read; \
             `--dependency` reads a pinned path dependency"
        );
    };
    let lock = load_lock(&crate::paths::tonpa_lock_path(root))?;
    let locked = lock.packages.iter().find(|p| p.name == name);
    if locked.and_then(|p| p.rev.as_deref()) != Some(rev) {
        bail!(
            "'{name}' is declared at {rev} and locked at {}\n  run `yidam tonpa install` to \
             lock the declared commit",
            locked.and_then(|p| p.rev.as_deref()).unwrap_or("nothing")
        );
    }
    let sibling = crate::worktree::sibling(root, rel);
    if !sibling.is_dir() {
        bail!(
            "'{name}' needs its sibling repository, and there is none at {}\n  \
             `--dependency` reads git objects; the unpacked copy under .yidam/tonpa/ has none",
            sibling.display()
        );
    }
    Ok((sibling, rev.to_string()))
}

// ── where a dependency's corpus is ────────────────────────────────────────────

/// How a dependency arrived, which is what decides whether it can be pinned.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DependencyKind {
    /// Unpacked under `.yidam/tonpa/<name>/` and pinned: from a fetched bundle, or written
    /// out of a sibling's git objects at a commit (a pinned path, #1466). The two are one kind
    /// because every reader asks the same of both — read the unpacked copy, take the pin from
    /// its `manifest.yml`.
    Fetched,
    /// Read in place from a sibling repository's working tree, unpinned.
    Path,
}

/// A dependency resolved to the directory its corpus is actually read from.
#[derive(Debug, Clone)]
pub struct ResolvedDependency {
    pub name: String,
    /// The directory holding `<class>/<name>.yml` instance files.
    pub corpus_dir: PathBuf,
    pub kind: DependencyKind,
}

/// Every dependency whose corpus can be read right now, sorted by name.
///
/// Path dependencies come from `tonpa.toml`. Fetched ones, pinned paths among them, come from
/// `tonpa.lock` (#1995): each package the lock names whose copy at `.yidam/tonpa/<name>/`
/// holds a `manifest.yml`, read from `<copy>/corpus` under the lock's spelling of the name.
/// Nothing walks the disk. A copy the lock does not name is not read, so the graph reads what
/// `tonpa verify` checks and no more; and on a disk that folds letter case a name is the one
/// the lock holds, not the disk's spelling of a directory another name created first (#1999).
///
/// A locked package with no copy on disk is skipped rather than reported: a declared but
/// uninstalled dependency is `tonpa verify`'s and `doctor`'s question, not this one. A path
/// dependency has nothing to install, so the declaration is all there is.
///
/// **A `tonpa.lock` that does not load is an error**, [`load_lock`]'s, on one line naming the
/// file, and every reader of the dependency set carries it. A missing lock is not one: it
/// means nothing fetched. **So is a `tonpa.toml` that does not load** (#2003), [`load_config`]'s,
/// a syntax error or a refused name alike; a missing `tonpa.toml` means nothing declared.
///
/// A path that does not resolve is skipped rather than reported here — a sibling checkout
/// that is not on this machine is a normal state for a repository someone else cloned, and
/// this function answers "what can be read", not "what is wrong".
pub fn resolved(root: &Path) -> anyhow::Result<Vec<ResolvedDependency>> {
    let mut out: Vec<ResolvedDependency> = Vec::new();

    // Path dependencies, declared in tonpa.toml and read where they sit. A file that does not
    // load is `load_config`'s error, carried as the lock's is below (#2003): answering without
    // its declarations would read as an answer over the whole dependency set.
    let config = load_config(&crate::paths::tonpa_config_path(root))?;
    for (name, dep) in &config.dependencies {
        // A pinned path is read from its materialised copy under `.yidam/tonpa/`, which the
        // lock names and the list below reads. Reading the sibling's working tree here would
        // be reading exactly what the pin exists not to read.
        if !dep.is_live_path() {
            continue;
        }
        let Some(rel) = &dep.path else { continue };
        // Relative to the repository root, which is what a person writing `../sibling` in
        // `.yidam/tonpa.toml` means — not relative to the config file two levels down.
        let corpus_dir = crate::paths::yidam_corpus_dir(&crate::worktree::sibling(root, rel));
        if corpus_dir.is_dir() {
            out.push(ResolvedDependency {
                name: name.clone(),
                corpus_dir,
                kind: DependencyKind::Path,
            });
        }
    }

    // Fetched dependencies, by the names tonpa.lock holds, `<name>` nested or not.
    let mut fetched: Vec<ResolvedDependency> = locked_copies(root)?;
    // A name declared as a path dependency wins over an unpacked directory of the same
    // name. The path form is the one someone is actively editing; silently preferring a
    // stale unpacked copy would make an edit appear to have no effect, which is the one
    // failure a development loop must not have.
    fetched.retain(|f| !out.iter().any(|p| p.name == f.name));
    out.extend(fetched);

    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

/// The dependencies `tonpa.toml` declares whose corpus cannot be read here, by name.
///
/// [`resolved`] leaves these out in silence, which is right for a reader and wrong for a writer:
/// a citation into one reads as a dangling citation, and a proposal about that would record a
/// question about the machine as one about the corpus.
pub(crate) fn unread(root: &Path) -> anyhow::Result<Vec<String>> {
    let read = resolved(root)?;
    let declared = load_config(&crate::paths::tonpa_config_path(root))?.dependencies;
    Ok(declared
        .into_keys()
        .filter(|name| !read.iter().any(|dep| &dep.name == name))
        .collect())
}

/// Each package `tonpa.lock` names, with the `sha256` it pins, first entry per name (#2349).
///
/// What `embed` stamps on a fetched dependency's records and `index-status` compares the
/// index's copy of against. The archive hash for a bundle and [`corpus_digest`] for a pinned
/// path: either moves exactly when what is installed does, so no file is read to compare.
pub fn locked_digests(root: &Path) -> anyhow::Result<std::collections::BTreeMap<String, String>> {
    let lock = load_lock(&crate::paths::tonpa_lock_path(root))?;
    let mut out = std::collections::BTreeMap::new();
    for package in lock.packages {
        out.entry(package.name).or_insert(package.sha256);
    }
    Ok(out)
}

/// The public base each installed dependency's nodes are cited under, by name (RFC-0027 §5).
///
/// From the lock, for a package [`resolved`] reads from its unpacked copy. A live path is never
/// here, though an entry of its name may remain: it has no pin for a base to go with. Nor is a
/// package whose copy is of another commit than the lock pins, as after a pull with no
/// `tonpa install`, nor one whose recorded base is not [`crate::public_base::citable`].
pub fn public_bases(root: &Path) -> anyhow::Result<BTreeMap<String, String>> {
    let read = resolved(root)?;
    let lock = load_lock(&crate::paths::tonpa_lock_path(root))?;
    let mut out = BTreeMap::new();
    for dep in read.iter().filter(|d| d.kind == DependencyKind::Fetched) {
        // The first entry of a name is the one that is read, as in `locked_copies`.
        let Some(locked) = lock.packages.iter().find(|p| p.name == dep.name) else {
            continue;
        };
        let Some(base) = locked.public_base.as_deref() else {
            continue;
        };
        let copy = crate::paths::tonpa_dir(root).join(&dep.name);
        if read_manifest(&copy).is_none_or(|m| m.commit != locked.commit) {
            continue;
        }
        if let Ok(base) = crate::public_base::citable(base) {
            out.insert(dep.name.clone(), base);
        }
    }
    Ok(out)
}

/// Every package `tonpa.lock` names whose copy is on disk, under the lock's spelling, once
/// per name (#1995).
///
/// A copy is on disk when `.yidam/tonpa/<name>/manifest.yml` is a file. A fetched bundle
/// carries one, and a pinned path's copy is written with one, so both kinds are read; it is
/// the test the walk of `.yidam/tonpa/` this replaces used to tell a copy from a directory.
/// A lock naming one package twice reads it once, from its first entry.
fn locked_copies(root: &Path) -> anyhow::Result<Vec<ResolvedDependency>> {
    let tonpa_dir = crate::paths::tonpa_dir(root);
    let lock = load_lock(&crate::paths::tonpa_lock_path(root))?;
    let mut out: Vec<ResolvedDependency> = Vec::new();
    for package in lock.packages {
        let copy = tonpa_dir.join(&package.name);
        if out.iter().any(|d| d.name == package.name) || !copy.join("manifest.yml").is_file() {
            continue;
        }
        out.push(ResolvedDependency {
            name: package.name,
            corpus_dir: copy.join("corpus"),
            kind: DependencyKind::Fetched,
        });
    }
    Ok(out)
}

// ── one name, two corpora ─────────────────────────────────────────────────────

/// A path dependency and an unpacked bundle that claim one name and are not the same corpus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShadowedDependency {
    pub name: String,
    /// Genesis hash of the sibling repository the path dependency points at.
    pub path_genesis: String,
    /// Genesis hash from the unpacked bundle's `manifest.yml`.
    pub fetched_genesis: String,
}

/// Names under which two *different* corpora are installed, one shadowing the other.
///
/// [`resolved`] drops the unpacked copy when a path dependency claims its name, and does so
/// silently — deliberately, because the overwhelmingly common case is that they are the same
/// corpus in two forms: someone fetched a dependency and then pointed at a local checkout of
/// it to edit. Reporting every shadow would report that, constantly, for no defect.
///
/// **The genesis digest is what separates the two cases**, and it is the whole reason
/// RFC-0032 §4.5 asked the manifest for one. Same hash: one corpus read two ways, and
/// preferring the checkout is right. Different hash: two corpora claim one name, the reader
/// is silently reading one of them, and `tonpa.lock` pins the other — a wrong answer rather
/// than a missing one, which nothing could say before the manifest carried the field.
///
/// Silent when either side's hash is unknown: a sibling that is not a git repository, or a
/// bundle produced before `genesis_hash` existed. **Unknown is not different.** Guessing
/// either way would either invent a conflict or hide one, and the honest answer to "are these
/// the same corpus" with one identity missing is that it cannot be told.
///
/// Mirrors [`resolved`]'s own condition rather than restating it: a path dependency whose
/// corpus directory is not there does not shadow anything, because `resolved` skips it and
/// the unpacked copy is what gets read.
///
/// `config` is the caller's loaded `tonpa.toml`, for [`unreadable_manifests`]'s reason.
pub fn shadowed(root: &Path, config: &TonpaConfig) -> Vec<ShadowedDependency> {
    let tonpa_dir = crate::paths::tonpa_dir(root);
    let mut out: Vec<ShadowedDependency> = Vec::new();

    for (name, dep) in &config.dependencies {
        // A pinned path's unpacked copy is that sibling at a commit, written by `tonpa` and
        // read *instead of* the checkout — nothing is shadowed.
        if !dep.is_live_path() {
            continue;
        }
        let Some(rel) = &dep.path else { continue };
        let sibling = crate::worktree::sibling(root, rel);
        if !crate::paths::yidam_corpus_dir(&sibling).is_dir() {
            continue;
        }
        let unpacked = tonpa_dir.join(name);
        let Some(manifest) = read_manifest(&unpacked) else {
            continue;
        };
        // The corpus id when the manifest carries one (RFC-0064 §2.2), which every manifest
        // written since does, a projection's included. The genesis hash only for a manifest
        // from before the field, and that fallback cannot hide a projection: its manifest
        // always carries `corpus_id`. A sibling whose id cannot be read is unknown, not
        // different.
        let pair = match manifest.corpus_id {
            Some(fetched) => crate::projection::corpus_id(&sibling)
                .ok()
                .flatten()
                .map(|path| (path, fetched)),
            None => crate::git::genesis_hash(&sibling).zip(manifest.genesis_hash),
        };
        let Some((path_genesis, fetched_genesis)) = pair else {
            continue;
        };
        if path_genesis != fetched_genesis {
            out.push(ShadowedDependency {
                name: name.clone(),
                path_genesis,
                fetched_genesis,
            });
        }
    }

    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// The `manifest.yml` inside a bundle's archive, which is what the lock's hash covers. The copy
/// unpacked beside it is a file anybody may have edited. Its mark is [`says_uncommitted`]'s.
#[cfg(feature = "tonpa")]
pub(crate) fn archived_manifest(data: &[u8]) -> anyhow::Result<BundleManifest> {
    use std::io::Read;
    crate::archive::check(data)?;
    refuse_unknown_version(data)?;
    let mut archive = tar::Archive::new(flate2::read::GzDecoder::new(std::io::Cursor::new(data)));
    for entry in archive.entries()? {
        let entry = entry?;
        if entry.path()?.to_string_lossy() == "manifest.yml" {
            let mut buf = Vec::new();
            entry
                .take(crate::archive::MAX_MANIFEST)
                .read_to_end(&mut buf)?;
            return Ok(BundleManifest {
                uncommitted: says_uncommitted(data),
                ..parse_manifest(&String::from_utf8_lossy(&buf))
            });
        }
    }
    Ok(BundleManifest {
        uncommitted: says_uncommitted(data),
        ..Default::default()
    })
}

/// Unpack a bundle into `dest`, and decode the `manifest.yml` it carried.
///
/// Returns the reason the manifest did not decode alongside it, rather than folding it away:
/// the manifest is where a bundle says *which corpus this is*, `install_package` writes three
/// of its fields into `tonpa.lock`, and a manifest read through `unwrap_or_default()` put a pin
/// in the lock saying the bundle declared none of them (#1081). Absence is legitimate in this
/// format — an older bundle predates the fields — which is exactly why an unreadable manifest
/// cannot be told from one by looking at the decoded value. The mark is [`says_uncommitted`]'s,
/// and is there whether or not the rest decoded.
///
/// A git directory the bundle holds is not written (#2955). It is no part of the corpus, and an
/// earlier release may have packed one.
///
/// What was written is then looked at on disk. A disk may take two names for one, by case or by
/// form, and only it can say which: directories the archive holds apart may be one git directory
/// there. Such a bundle is refused and `dest` removed, whether or not the unpacking came to its
/// end.
pub fn extract_bundle(
    data: &[u8],
    dest: &Path,
) -> anyhow::Result<(BundleManifest, Option<String>)> {
    use anyhow::Context;
    // Before anything is written: a refused bundle leaves nothing behind.
    crate::archive::check(data)?;
    refuse_unknown_version(data)?;
    let git = GitEntries::of(data)?;
    if git.at_the_top() {
        anyhow::bail!(
            "the bundle is laid out as a git directory, which `yidam bundle` never writes"
        );
    }
    let unpacked = unpack_entries(data, dest, &git);
    if let Some(at) = git_dir_on_disk(dest) {
        std::fs::remove_dir_all(dest).with_context(|| {
            format!(
                "removing {}, which holds a git directory a bundle unpacked to",
                dest.display()
            )
        })?;
        anyhow::bail!(
            "the bundle unpacks to a git directory at {}, which `yidam bundle` never writes; \
             what was unpacked is removed",
            at.display()
        );
    }
    let (mut manifest, unreadable) = unpacked?;
    manifest.uncommitted = says_uncommitted(data);
    Ok((manifest, unreadable))
}

/// Refuse to change what is at `<tonpa_dir>/<rel>` through a link.
///
/// `.yidam`, `.yidam/tonpa` and each directory from there down to `rel` itself are looked at and
/// not followed. tonpa makes every one of them itself, and one not there yet is fine.
///
/// What installs calls this before it fetches or makes anything, rather than [`extract_bundle`]
/// at the end of it: by then the directories are made, and a pinned path is not unpacked at all.
pub(crate) fn refuse_linked(tonpa_dir: &Path, rel: &str) -> anyhow::Result<()> {
    let mut held: Vec<PathBuf> = tonpa_dir
        .parent()
        .map(Path::to_path_buf)
        .into_iter()
        .collect();
    held.push(tonpa_dir.to_path_buf());
    for part in Path::new(rel).components() {
        held.push(held[held.len() - 1].join(part));
    }
    match held.iter().find(|at| is_link(at)) {
        Some(at) => Err(linked(tonpa_dir, at)),
        None => Ok(()),
    }
}

/// [`refuse_linked`] for `.yidam/tonpa.toml`, which is beside `.yidam/tonpa` and not in it.
#[cfg(feature = "tonpa")]
pub(crate) fn refuse_linked_config(config_path: &Path) -> anyhow::Result<()> {
    let tonpa_dir = config_path.with_extension("");
    match [config_path.parent(), Some(config_path)]
        .into_iter()
        .flatten()
        .find(|at| is_link(at))
    {
        Some(at) => Err(linked(&tonpa_dir, at)),
        None => Ok(()),
    }
}

/// [`refuse_linked`], and the same of a link anywhere inside `<tonpa_dir>/<name>`: for a cluster
/// pod, which installs into the tree it checked out. A copy that tonpa installed holds no link.
pub(crate) fn refuse_linked_copy(tonpa_dir: &Path, name: &str) -> anyhow::Result<()> {
    refuse_linked(tonpa_dir, name)?;
    match walkdir::WalkDir::new(tonpa_dir.join(name))
        .into_iter()
        .filter_map(Result::ok)
        .find(|e| is_link(e.path()))
    {
        Some(e) => Err(linked(tonpa_dir, e.path())),
        None => Ok(()),
    }
}

fn is_link(at: &Path) -> bool {
    at.symlink_metadata().is_ok_and(|m| m.is_symlink())
}

fn linked(tonpa_dir: &Path, at: &Path) -> anyhow::Error {
    let root = tonpa_dir.ancestors().nth(2).unwrap_or(tonpa_dir);
    anyhow::anyhow!(
        "`{}` is a symlink, so nothing is installed, written or removed through it; remove it, \
         or put a real file or directory in its place",
        crate::paths::rel_to(root, at)
    )
}

/// The first git directory or `.git` file at or under `dest`, by the names the disk gives.
pub(crate) fn git_dir_on_disk(dest: &Path) -> Option<PathBuf> {
    git_dirs_on_disk(dest)
        .next()
        .map(walkdir::DirEntry::into_path)
}

/// Each of them. `dest` itself is held to its layout alone. An entry that cannot be read is passed
/// over, as git could not read it.
fn git_dirs_on_disk(dest: &Path) -> impl Iterator<Item = walkdir::DirEntry> {
    walkdir::WalkDir::new(dest)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| !crate::walk::not_git(e))
}

/// Write the entries of an archive [`extract_bundle`] has checked, less those `git` holds.
fn unpack_entries(
    data: &[u8],
    dest: &Path,
    git: &GitEntries,
) -> anyhow::Result<(BundleManifest, Option<String>)> {
    use anyhow::Context;
    use std::io::Read;
    std::fs::create_dir_all(dest).with_context(|| format!("creating {}", dest.display()))?;

    // Cache the raw archive for future verify / reinstall without re-fetch
    std::fs::write(dest.join("bundle.yiz"), data)?;

    let gz = flate2::read::GzDecoder::new(std::io::Cursor::new(data));
    let mut archive = tar::Archive::new(gz);
    let mut manifest_yaml = String::new();

    for entry in archive.entries()? {
        let mut entry = entry?;
        let rel = entry.path()?.to_path_buf();
        // A cluster asker unpacks bytes it fetched from a url (#1217), so an entry is held to
        // the directory it is unpacked into: no `..`, no root, no prefix.
        if !rel.components().all(|c| {
            matches!(
                c,
                std::path::Component::Normal(_) | std::path::Component::CurDir
            )
        }) {
            anyhow::bail!("the bundle has an entry outside itself: {}", rel.display());
        }
        if git.hold(&entry_parts(&rel)) {
            continue;
        }
        let dest_path = dest.join(&rel);

        if let Some(parent) = dest_path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        if rel.to_string_lossy() == "manifest.yml" {
            let size = entry.size();
            if size > crate::archive::MAX_MANIFEST {
                anyhow::bail!("the bundle's manifest.yml is {size} bytes, too large to read");
            }
            let mut buf = Vec::new();
            entry.read_to_end(&mut buf)?;
            manifest_yaml = String::from_utf8_lossy(&buf).to_string();
            std::fs::write(&dest_path, &buf)
                .with_context(|| format!("writing {}", dest_path.display()))?;
        } else if rel.to_string_lossy() != "bundle.yiz" {
            // Not over the bundle.yiz sentinel written above. Streamed, so an entry's size is
            // not held in memory.
            let mut file = std::fs::File::create(&dest_path)
                .with_context(|| format!("writing {}", dest_path.display()))?;
            std::io::copy(&mut entry, &mut file)
                .with_context(|| format!("writing {}", dest_path.display()))?;
        }
    }

    Ok(parse_manifest_reporting(&manifest_yaml))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Git removes `objects/maintenance.lock` when its maintenance ends, which may be between the
    /// listing of a tree and the reading of it (#2955).
    #[test]
    fn a_file_that_goes_between_the_listing_and_the_reading() {
        let tmp = tempfile::tempdir().unwrap();
        let lock = tmp.path().join("critic/.git/objects/maintenance.lock");
        std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
        std::fs::write(&lock, "").unwrap();
        let role = tmp.path().join("critic/role.toml");
        std::fs::write(&role, "x").unwrap();

        let listed = tree_files(tmp.path()).unwrap();
        std::fs::remove_file(&lock).unwrap();
        let want = [("critic/role.toml".to_string(), b"x".to_vec())];
        assert_eq!(read_files(listed.clone()).unwrap(), want);

        // A file of the tree is not passed over.
        std::fs::remove_file(&role).unwrap();
        let e = read_files(listed).unwrap_err().to_string();
        assert!(e.contains("role.toml"), "{e}");
    }

    /// A role is hashed by its own files, wherever a repository is among them.
    #[test]
    fn a_nested_git_directory_is_in_no_digest() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        std::fs::create_dir_all(root.join("critic/deep")).unwrap();
        std::fs::write(root.join("critic/role.toml"), "x").unwrap();
        std::fs::write(root.join("critic/deep/a.toml"), "x").unwrap();
        let (roles, tree) = (roles_digests(root).unwrap(), corpus_digest(root).unwrap());
        for at in [".git", "critic/.git"] {
            std::fs::create_dir(root.join(at)).unwrap();
            std::fs::write(root.join(at).join("HEAD"), "x").unwrap();
        }
        std::fs::write(root.join("critic/deep/.git"), "gitdir: x\n").unwrap();
        assert_eq!(roles_digests(root).unwrap(), roles);
        assert_eq!(corpus_digest(root).unwrap(), tree);
    }

    /// An earlier release packed one, and what it built still matches its own unpacked copy.
    #[test]
    fn an_archive_that_holds_a_nested_git_directory_matches_its_copy() {
        use crate::archive::hostile::{file, gz};
        let tmp = tempfile::tempdir().unwrap();
        let held = [
            ("roles/critic/role.toml", "x"),
            ("roles/.git/HEAD", "ref: refs/heads/main\n"),
            ("roles/critic/.git/HEAD", "ref: refs/heads/main\n"),
        ];
        let packed: Vec<_> = held.iter().map(|(n, b)| file(n, b.as_bytes())).collect();
        let archive = gz(&packed);
        for (name, body) in held {
            let at = tmp.path().join(name);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, body).unwrap();
        }
        assert!(unpacked_matches_archive(&archive, tmp.path()).unwrap());
        std::fs::write(tmp.path().join("roles/critic/role.toml"), "y").unwrap();
        assert!(!unpacked_matches_archive(&archive, tmp.path()).unwrap());
    }

    /// A fetched copy is mended by deleting the git directory alone: its `bundle.yiz`, which may
    /// be the last copy of the locked bytes, stays. A submodule's `.git` file is no fault.
    #[test]
    fn a_fetched_copy_verifies_once_its_git_directory_is_deleted() {
        use crate::archive::hostile::{file, gz};
        let tmp = tempfile::tempdir().unwrap();
        let held = [
            ("manifest.yml", "instances: 0\n"),
            ("roles/critic/role.toml", "x"),
            ("roles/critic/.git", "gitdir: x\n"),
            ("roles/x.git/HEAD", "x"),
            ("roles/x.git/objects/x", "x"),
            ("roles/x.git/refs/x", "x"),
            ("roles/judge/.git/config", "x"),
        ];
        let packed: Vec<_> = held.iter().map(|(n, b)| file(n, b.as_bytes())).collect();
        let archive = gz(&packed);
        let locked: LockedPackage = toml::from_str(&format!(
            "name = \"org/up\"\nurl = \"https://example.invalid/x.yiz\"\nsha256 = \"{}\"\n",
            sha256_hex(&archive)
        ))
        .unwrap();
        // As an earlier release unpacked it.
        let copy = tmp.path().join("org/up");
        for (name, body) in held {
            std::fs::create_dir_all(copy.join(name).parent().unwrap()).unwrap();
            std::fs::write(copy.join(name), body).unwrap();
        }
        std::fs::write(copy.join("bundle.yiz"), &archive).unwrap();

        let mut named = Vec::new();
        while let Some(why) = git_dir_installed("org/up", tmp.path(), &locked) {
            let e = verify_installed("org/up", tmp.path(), &locked).unwrap_err();
            assert_eq!(e.to_string(), why);
            let (_, advice) = why.split_once("delete .yidam/tonpa/org/up/").unwrap();
            let rel = advice.strip_suffix(" and leave the rest").unwrap();
            std::fs::remove_dir_all(copy.join(rel)).unwrap();
            named.push(rel.to_string());
        }
        named.sort();
        assert_eq!(named, ["roles/judge/.git", "roles/x.git"]);
        assert!(copy.join("roles/critic/.git").is_file());
        assert!(verify_installed("org/up", tmp.path(), &locked).unwrap());
    }

    /// What git calls a repository, under each name it goes by.
    #[test]
    fn a_git_directory_in_a_bundle_is_not_unpacked() {
        use crate::archive::hostile::{file, gz};
        let kept = [
            ("manifest.yml", "instances: 1\n"),
            ("corpus/note/a.yml", "class: note\n"),
            ("roles/critic/role.toml", "x"),
            ("roles/critic/HEAD", "x"),
        ];
        let left_out = [
            "roles/.git/HEAD",
            "./roles/critic/.GIT/config",
            "corpus/note/.git",
            "roles/x.git/HEAD",
            "roles/x.git/config",
            "roles/x.git/objects/aa/b",
            "roles/x.git/packed-refs",
            "roles/.bare/head",
            "roles/.Bare/Objects/aa/b",
            "roles/.bare/refs/heads/main",
            "roles/linked/HEAD",
            "roles/linked/commondir",
        ];
        let mut packed: Vec<_> = left_out.iter().map(|n| file(n, b"x")).collect();
        packed.extend(kept.iter().map(|(n, b)| file(n, b.as_bytes())));
        let archive = gz(&packed);

        let tmp = tempfile::tempdir().unwrap();
        let dest = tmp.path().join("up");
        extract_bundle(&archive, &dest).unwrap();
        let mut want: Vec<&str> = kept.iter().map(|k| k.0).chain(["bundle.yiz"]).collect();
        want.sort_unstable();
        let mut found: Vec<String> = files_below(&dest, |_| true)
            .unwrap()
            .into_iter()
            .map(|f| f.0)
            .collect();
        found.sort();
        assert_eq!(found, want);
        for dir in ["roles/.git", "roles/x.git", "roles/linked"] {
            assert!(!dest.join(dir).exists(), "{dir}");
        }
        assert!(unpacked_matches_archive(&archive, &dest).unwrap());

        // A copy an earlier release unpacked holds them, and is still that bundle's.
        for name in ["HEAD", "config", "objects/aa/b", "packed-refs"] {
            let at = dest.join("roles/x.git").join(name);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, "x").unwrap();
        }
        assert!(unpacked_matches_archive(&archive, &dest).unwrap());

        // One with no `HEAD` file is no git directory, on either side.
        let dir = gz(&[
            file("roles/a/HEAD/x", b"x"),
            file("roles/a/objects/x", b"x"),
            file("roles/a/refs/x", b"x"),
        ]);
        let dest = tmp.path().join("dir");
        extract_bundle(&dir, &dest).unwrap();
        assert!(dest.join("roles/a/HEAD/x").is_file());
        assert!(unpacked_matches_archive(&dir, &dest).unwrap());

        let deep = crate::archive::hostile::long_name(MAX_ENTRY_PATH + 1);
        assert!(extract_bundle(&deep, &tmp.path().join("deep")).is_err());

        let top = gz(&[
            file("HEAD", b"x"),
            file("objects/a", b"x"),
            file("refs/a", b"x"),
        ]);
        let dest = tmp.path().join("top");
        assert!(extract_bundle(&top, &dest).is_err());
        assert!(!dest.exists());
    }

    /// Names that are different in an archive and one on a disk that folds them (APFS, NTFS). A disk
    /// that does not has two directories, neither of them git's, and unpacks the bundle: so this
    /// asserts the refusal only where the disk folds the names each archive relies on.
    #[test]
    fn a_git_directory_that_only_the_disk_makes_is_refused() {
        use crate::archive::hostile::{file, gz};
        let tmp = tempfile::tempdir().unwrap();
        let folds = |a: &str, b: &str| {
            std::fs::write(tmp.path().join(a), "").unwrap();
            tmp.path().join(b).exists()
        };
        let (head, config) = ("ref: refs/heads/main\n", "[core]\n\tbare = true\n");
        for (case, folded, held) in [
            (
                "case",
                folds("\u{c9}", "\u{e9}"),
                [
                    ("roles/\u{c9}/HEAD", head),
                    ("roles/\u{e9}/config", config),
                    ("roles/\u{e9}/objects/x", "x"),
                    ("roles/\u{e9}/refs/x", "x"),
                ],
            ),
            (
                "form",
                folds("a\u{e9}", "ae\u{301}"),
                [
                    ("roles/a\u{e9}/HEAD", head),
                    ("roles/ae\u{301}/config", config),
                    ("roles/ae\u{301}/objects/x", "x"),
                    ("roles/ae\u{301}/refs/x", "x"),
                ],
            ),
            (
                "letter",
                folds("\u{17f}", "s"),
                [
                    ("roles/x/HEAD", head),
                    ("roles/x/config", config),
                    ("roles/x/object\u{17f}/x", "x"),
                    ("roles/x/ref\u{17f}/x", "x"),
                ],
            ),
        ] {
            let mut packed = vec![file("manifest.yml", b"instances: 0\n")];
            packed.extend(held.iter().map(|(n, b)| file(n, b.as_bytes())));
            let dest = tmp.path().join(case);
            // On an entry that cannot be written too, which stops the unpacking part way.
            for last in ["roles/z/role.toml", "manifest.yml/x"] {
                let mut packed = packed.clone();
                packed.push(file(last, b"x"));
                let unpacked = extract_bundle(&gz(&packed), &dest);
                if folded {
                    let e = unpacked.unwrap_err().to_string();
                    assert!(e.contains("git directory"), "{case}: {e}");
                    assert!(!dest.exists(), "{case}");
                } else {
                    assert_eq!(unpacked.is_ok(), last.ends_with(".toml"), "{case}");
                }
            }
        }
    }

    /// Git commits a bare repository's files, so a pin's hash is over them, and the copy on disk
    /// is held to that hash.
    #[test]
    fn a_committed_bare_repository_is_in_the_digest_and_not_in_the_tree() {
        let tmp = tempfile::tempdir().unwrap();
        let bare = tmp.path().join("critic/x.git");
        for dir in ["objects", "refs"] {
            std::fs::create_dir_all(bare.join(dir)).unwrap();
        }
        std::fs::write(bare.join("HEAD"), "x").unwrap();
        let held = [("critic/x.git/HEAD".to_string(), b"x".to_vec())];
        assert_eq!(corpus_digest(tmp.path()).unwrap(), tree_digest(&held));
        assert_eq!(tree_entries(tmp.path()).unwrap(), []);
    }

    /// #2899: nothing else in a manifest hides the mark, and nothing but `true` is one.
    #[test]
    fn a_bundle_says_it_is_uncommitted_whatever_else_it_says() {
        use crate::archive::hostile::{file, gz};
        let says = |name: &str, manifest: &str| {
            let node = file("corpus/a.yml", b"uncommitted: true\n");
            says_uncommitted(&gz(&[node, file(name, manifest.as_bytes())])[..])
        };
        for marked in [
            "uncommitted: true\n",
            "bundle_version: \"2\"\nuncommitted: true\n",
            "commit: [abc1234]\nuncommitted: true\n",
        ] {
            assert!(says("manifest.yml", marked), "{marked}");
            assert!(says("./manifest.yml", marked), "{marked}");
        }
        for unmarked in [
            "",
            "commit: \"abc1234\"\n",
            "uncommitted: false\n",
            "uncommitted: \"true\"\n",
            "uncommitted: true\n  : not yaml\n",
        ] {
            assert!(!says("manifest.yml", unmarked), "{unmarked}");
        }
        assert!(!says("index/manifest.yml", "uncommitted: true\n"));
        assert!(!says_uncommitted(&b"a bundle"[..]));
        assert!(!says_uncommitted(&b""[..]));
    }

    /// #2908: the gate, `tonpa install` and `tonpa install` again read one mark from one bundle,
    /// however odd its manifests are.
    #[test]
    fn a_marked_bundle_is_marked_to_every_reader() {
        use crate::archive::hostile::{file, gz};
        const MARKED: &[u8] = b"commit: \"abc1234\"\nuncommitted: true\n";
        const CLEAN: &[u8] = b"commit: \"abc1234\"\n";
        let not_utf8 = [&b"domain: \"caf\xe9\"\n"[..], MARKED].concat();
        let mistyped = b"commit: [abc1234]\nuncommitted: true\n";
        let tmp = tempfile::tempdir().unwrap();
        for (case, manifests, want) in [
            ("clean", vec![("manifest.yml", CLEAN)], false),
            ("marked", vec![("manifest.yml", MARKED)], true),
            ("not UTF-8", vec![("manifest.yml", &not_utf8[..])], true),
            (
                "the last of two",
                vec![("manifest.yml", CLEAN), ("manifest.yml", MARKED)],
                true,
            ),
            (
                "the first of two",
                vec![("manifest.yml", MARKED), ("manifest.yml", CLEAN)],
                true,
            ),
            ("another spelling", vec![("./manifest.yml", MARKED)], true),
            (
                "another field mistyped",
                vec![("manifest.yml", &mistyped[..])],
                true,
            ),
        ] {
            let mut entries: Vec<_> = manifests.iter().map(|(n, b)| file(n, b)).collect();
            entries.push(file("corpus/a.yml", b"label: a\n"));
            let bundle = gz(&entries);
            assert_eq!(says_uncommitted(&bundle[..]), want, "{case}: sent");
            let (read, _) = extract_bundle(&bundle, &tmp.path().join(case)).unwrap();
            assert_eq!(read.uncommitted, want, "{case}: installed");
            #[cfg(feature = "tonpa")]
            assert_eq!(
                archived_manifest(&bundle).unwrap().uncommitted,
                want,
                "{case}: installed again"
            );
        }
        // Cut off after the manifest, inside the next entry.
        let whole = gz(&[file("manifest.yml", MARKED), file("corpus/a.yml", b"a")]);
        let mut tar = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&whole[..]), &mut tar)
            .unwrap();
        let mut cut = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        std::io::Write::write_all(&mut cut, &tar[..1100]).unwrap();
        assert!(says_uncommitted(&cut.finish().unwrap()[..]));
    }

    /// D9 of RFC-0099 (#2598). The second version also changes a field's type, which is what a
    /// breaking change to the format looks like.
    #[test]
    fn a_bundle_of_another_version_is_refused_by_the_value_it_states() {
        use crate::archive::hostile::{file, gz};
        let tmp = tempfile::tempdir().unwrap();
        let bundle = |name: &str, manifest: &str| {
            gz(&[
                file(name, manifest.as_bytes()),
                file("corpus/a.yml", b"label: a\n"),
            ])
        };

        for stated in [
            "bundle_version: \"2\"\ncommit: \"abc1234\"\n",
            "bundle_version: 2\ncommit: [abc1234]\n",
        ] {
            for name in ["manifest.yml", "./manifest.yml"] {
                let dest = tmp.path().join("refused");
                let err = extract_bundle(&bundle(name, stated), &dest)
                    .expect_err("an unknown bundle_version was unpacked")
                    .to_string();
                assert!(err.contains("bundle_version \"2\""), "{err}");
                assert!(!dest.exists(), "a refused bundle left files behind");
            }
            // The copy already on disk, and the one in the archive beside it.
            let (read, why) = parse_manifest_reporting(stated);
            assert_eq!(read.commit, None);
            assert!(why.unwrap().contains("bundle_version \"2\""));
            #[cfg(feature = "tonpa")]
            assert!(archived_manifest(&bundle("manifest.yml", stated)).is_err());
        }

        // What every bundle written so far says.
        let written = "bundle_version: \"1\"\ncommit: \"abc1234\"\n";
        let (read, why) =
            extract_bundle(&bundle("manifest.yml", written), &tmp.path().join("loaded")).unwrap();
        assert_eq!((read.commit.as_deref(), why), (Some("abc1234"), None));
    }

    // ── one manifest shape ────────────────────────────────────────────────────

    #[test]
    fn a_manifest_carrying_the_genesis_hash_decodes_it() {
        let m = parse_manifest(
            "bundle_version: \"1\"\ncommit: \"abc1234\"\ngenesis: \"2026-01-01\"\n\
             genesis_hash: \"da4eeb36530f1111222233334444555566667777\"\ninstances: 8\n",
        );
        assert_eq!(
            m.genesis_hash.as_deref(),
            Some("da4eeb36530f1111222233334444555566667777")
        );
        assert_eq!(m.commit.as_deref(), Some("abc1234"));
    }

    /// A mistyped base is a base nobody can use, and does not cost the manifest its commit.
    #[test]
    fn a_base_that_is_not_a_string_leaves_the_rest_of_the_manifest_read() {
        for mistyped in ["3", "[a, b]", "{url: x}", "true"] {
            let m = parse_manifest(&format!("commit: \"abc1234\"\npublic_base: {mistyped}\n"));
            assert_eq!(m.commit.as_deref(), Some("abc1234"), "{mistyped}");
            assert!(crate::public_base::citable(&m.public_base.unwrap()).is_err());
        }
        assert_eq!(parse_manifest("public_base: null\n").public_base, None);
    }

    #[test]
    fn uncommitted_is_read_as_true_and_nothing_else_costs_the_commit() {
        for (stated, want) in [
            ("uncommitted: true\n", true),
            ("uncommitted: false\n", false),
            ("uncommitted: null\n", false),
            ("uncommitted: [a]\n", false),
            ("", false),
        ] {
            let (m, why) = parse_manifest_reporting(&format!("commit: \"abc1234\"\n{stated}"));
            assert_eq!((m.uncommitted, why), (want, None), "{stated:?}");
            assert_eq!(m.commit.as_deref(), Some("abc1234"), "{stated:?}");
        }
    }

    /// The base goes with the copy the lock pins (#2568): not with a copy of another commit,
    /// not with a working tree of the same name, and not where the lock's word is unusable.
    #[test]
    fn a_dependency_has_a_base_only_for_the_copy_the_lock_pins() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("host");
        let bases = |commit: &str, base: &str, toml: &str| {
            let copy = crate::paths::tonpa_dir(&root).join("up");
            std::fs::create_dir_all(copy.join("corpus")).unwrap();
            std::fs::write(copy.join("manifest.yml"), "commit: \"aaa\"\n").unwrap();
            std::fs::write(
                crate::paths::tonpa_lock_path(&root),
                format!(
                    "[[package]]\nname = \"up\"\nurl = \"u\"\nsha256 = \"00\"\n\
                     commit = \"{commit}\"\npublic_base = \"{base}\"\n"
                ),
            )
            .unwrap();
            std::fs::write(crate::paths::tonpa_config_path(&root), toml).unwrap();
            public_bases(&root).unwrap()
        };
        let held = BTreeMap::from([("up".to_string(), "https://up.example.org".to_string())]);
        assert_eq!(bases("aaa", "https://up.example.org/", ""), held);
        assert!(bases("bbb", "https://up.example.org", "").is_empty());
        assert!(bases("aaa", "up.example.org", "").is_empty());
        std::fs::create_dir_all(tmp.path().join("up/.yidam/corpus")).unwrap();
        let live = "[dependencies.up]\npath = \"../up\"\n";
        assert!(bases("aaa", "https://up.example.org", live).is_empty());
    }

    /// The versioning policy in one assertion: every bundle written before `genesis_hash`
    /// existed still decodes, and the field it does not carry reads as absent. A reader that
    /// errored here would make an additive field a breaking one.
    #[test]
    fn a_bundle_from_before_the_field_still_decodes_and_says_absent() {
        let m = parse_manifest(
            "bundle_version: \"1\"\ncommit: \"abc1234\"\ngenesis: \"2026-01-01\"\n\
             generated_at: 0\ndomain: \"d\"\nvector_index_model: null\n",
        );
        assert_eq!(m.genesis_hash, None);
        assert_eq!(m.commit.as_deref(), Some("abc1234"));
    }

    #[test]
    fn an_explicit_null_is_absent_and_not_a_parse_failure() {
        let m = parse_manifest("commit: \"abc1234\"\ngenesis_hash: null\n");
        assert_eq!(m.genesis_hash, None);
        assert_eq!(
            m.commit.as_deref(),
            Some("abc1234"),
            "a null in one field must not lose the others"
        );
    }

    /// A directory that is not an unpacked bundle and one whose manifest says little are
    /// different answers, and `shadowed` needs them to be: the first shadows nothing.
    #[test]
    fn a_directory_with_no_manifest_reads_as_no_manifest() {
        let tmp = tempfile::TempDir::new().unwrap();
        assert!(read_manifest(tmp.path()).is_none());
        std::fs::write(tmp.path().join("manifest.yml"), "not: a manifest\n").unwrap();
        assert!(read_manifest(tmp.path()).is_some());
    }

    /// The #1081 arm. The tolerance is unchanged — all fields absent — and the reason is now
    /// kept, which is the whole difference: every field here is `Option` so that *absence* is a
    /// legitimate answer, and that is exactly why nothing downstream could tell an unreadable
    /// manifest from a bundle built before the fields existed.
    #[test]
    fn a_manifest_that_does_not_parse_says_so_and_still_decodes_as_absent() {
        let (m, why) = parse_manifest_reporting("commit: \"unclosed\ngenesis: 2026-01-01\n");
        assert_eq!(m.commit, None, "the degradation is unchanged");
        assert_eq!(m.genesis, None);
        assert!(why.is_some(), "and it is now reported");
    }

    /// The negative control, over every shape a real manifest has: the current one, one from
    /// before `genesis_hash`, and an explicit null. A false positive here reports every
    /// installed dependency in every repository.
    #[test]
    fn a_manifest_that_parses_is_not_reported() {
        for yaml in [
            "bundle_version: \"1\"\ncommit: \"abc1234\"\ngenesis_hash: \"da4e\"\n",
            "bundle_version: \"1\"\ncommit: \"abc1234\"\n",
            "commit: \"abc1234\"\ngenesis_hash: null\n",
            "",
            "{}\n",
        ] {
            assert_eq!(parse_manifest_reporting(yaml).1, None, "{yaml:?}");
        }
    }

    /// `Some` with a reason, not `None`. The `Option` answers "is there a manifest here", and an
    /// unreadable one *is* an unpacked bundle — reporting it as not one would swap one wrong
    /// answer for another, and `shadowed` would then skip it for the wrong reason.
    #[test]
    fn a_present_but_unreadable_manifest_is_still_a_manifest() {
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::write(tmp.path().join("manifest.yml"), "commit: \"unclosed\n").unwrap();
        let (m, why) = read_manifest_reporting(tmp.path()).expect("the file is there");
        assert!(why.is_some());
        assert_eq!(m.commit, None);
    }

    // ── one name, two corpora ─────────────────────────────────────────────────

    use crate::git::fixture::git;

    /// A corpus with one commit, so it has a genesis hash of its own.
    fn corpus(dir: &Path) -> String {
        std::fs::create_dir_all(crate::paths::yidam_corpus_dir(dir)).unwrap();
        std::fs::write(
            crate::paths::yidam_corpus_dir(dir).join("a.ont.yml"),
            "x: 1\n",
        )
        .unwrap();
        crate::git::fixture::init(dir);
        git(dir, &["add", "-A"]);
        git(
            dir,
            &["commit", "-q", "--no-gpg-sign", "-m", "genesis: a corpus"],
        );
        crate::git::genesis_hash(dir).expect("the fixture repository has a root commit")
    }

    /// `root` declares `dep` as a path dependency pointing at `sibling`, and has an unpacked
    /// bundle of the same name whose manifest carries `unpacked_hash`.
    fn shadow_fixture(unpacked_hash: Option<&str>) -> (tempfile::TempDir, String) {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("root");
        let sibling = tmp.path().join("sibling");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::create_dir_all(&sibling).unwrap();
        let sibling_hash = corpus(&sibling);

        std::fs::create_dir_all(root.join(".yidam")).unwrap();
        std::fs::write(
            crate::paths::tonpa_config_path(&root),
            "[dependencies.dep]\npath = \"../sibling\"\n",
        )
        .unwrap();

        let unpacked = crate::paths::tonpa_dir(&root).join("dep");
        std::fs::create_dir_all(&unpacked).unwrap();
        let hash_line = match unpacked_hash {
            Some(h) => format!("genesis_hash: \"{h}\"\n"),
            None => String::new(),
        };
        std::fs::write(
            unpacked.join("manifest.yml"),
            format!("bundle_version: \"1\"\ncommit: \"abc1234\"\n{hash_line}"),
        )
        .unwrap();
        (tmp, sibling_hash)
    }

    fn root_of(tmp: &tempfile::TempDir) -> std::path::PathBuf {
        tmp.path().join("root")
    }

    /// The fixture's `tonpa.toml`, loaded as `doctor`'s check loads it before it asks.
    fn declared(root: &Path) -> TonpaConfig {
        load_config(&crate::paths::tonpa_config_path(root)).unwrap()
    }

    fn shadowed(root: &Path) -> Vec<ShadowedDependency> {
        super::shadowed(root, &declared(root))
    }

    fn unreadable_manifests(root: &Path) -> Vec<(String, String)> {
        super::unreadable_manifests(root, &declared(root))
    }

    /// The defect the digest exists to name. Nothing before this could say it: the two
    /// corpora agree on their declared name, and `genesis` is a *date*, which two corpora
    /// created on one day also agree on.
    #[test]
    fn two_different_corpora_under_one_name_are_reported() {
        let (tmp, sibling_hash) = shadow_fixture(Some("0000111122223333444455556666777788889999"));
        let found = shadowed(&root_of(&tmp));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].name, "dep");
        assert_eq!(found[0].path_genesis, sibling_hash);
        assert_eq!(
            found[0].fetched_genesis,
            "0000111122223333444455556666777788889999"
        );
    }

    /// The common case, and the reason `resolved` is silent: someone fetched a dependency
    /// and then pointed at a checkout of the same corpus to edit it. Reporting this would
    /// report the normal development loop as a defect.
    #[test]
    fn one_corpus_in_two_forms_is_not_a_shadow() {
        let (tmp, sibling_hash) = shadow_fixture(None);
        let unpacked = crate::paths::tonpa_dir(&root_of(&tmp)).join("dep");
        std::fs::write(
            unpacked.join("manifest.yml"),
            format!("bundle_version: \"1\"\ngenesis_hash: \"{sibling_hash}\"\n"),
        )
        .unwrap();
        assert!(shadowed(&root_of(&tmp)).is_empty());
    }

    /// Unknown is not different. A bundle produced before the field existed cannot be
    /// compared, and inventing a conflict there would make every pre-existing installation
    /// report one.
    #[test]
    fn a_bundle_with_no_digest_cannot_be_compared_and_is_not_reported() {
        let (tmp, _) = shadow_fixture(None);
        assert!(shadowed(&root_of(&tmp)).is_empty());
    }

    /// The other half of the same rule: a sibling that is not a git repository has no
    /// identity to compare either.
    #[test]
    fn a_sibling_that_is_not_a_repository_cannot_be_compared() {
        let (tmp, _) = shadow_fixture(Some("0000111122223333444455556666777788889999"));
        std::fs::remove_dir_all(tmp.path().join("sibling/.git")).unwrap();
        assert!(shadowed(&root_of(&tmp)).is_empty());
    }

    // ── an unpacked manifest nobody could read ────────────────────────────────

    /// Reported by name, and only for a dependency this repository declares.
    #[test]
    fn an_unpacked_manifest_that_does_not_parse_is_reported_by_name() {
        let (tmp, _) = shadow_fixture(None);
        let root = root_of(&tmp);
        assert!(
            unreadable_manifests(&root).is_empty(),
            "the fixture must start clean"
        );

        let unpacked = crate::paths::tonpa_dir(&root).join("dep");
        std::fs::write(unpacked.join("manifest.yml"), "commit: \"unclosed\n").unwrap();
        let found = unreadable_manifests(&root);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].0, "dep");
        assert!(!found[0].1.is_empty(), "the reason is carried");
    }

    /// A leftover directory under `.yidam/tonpa/` that no `tonpa.toml` names is read by nothing,
    /// so a finding about it would be a finding about a leftover rather than about this corpus.
    #[test]
    fn an_undeclared_unpacked_directory_is_not_reported() {
        let (tmp, _) = shadow_fixture(None);
        let root = root_of(&tmp);
        let stray = crate::paths::tonpa_dir(&root).join("nobody-declares-this");
        std::fs::create_dir_all(&stray).unwrap();
        std::fs::write(stray.join("manifest.yml"), "commit: \"unclosed\n").unwrap();
        assert!(unreadable_manifests(&root).is_empty());
    }

    /// A declared dependency with nothing unpacked is not this question's — `check_corpora`
    /// already reports it as not installed, and two lines about one state is one too many.
    #[test]
    fn a_dependency_with_nothing_unpacked_is_not_reported() {
        let (tmp, _) = shadow_fixture(None);
        let root = root_of(&tmp);
        std::fs::remove_dir_all(crate::paths::tonpa_dir(&root).join("dep")).unwrap();
        assert!(unreadable_manifests(&root).is_empty());
    }

    /// Mirrors `resolved`'s own condition. A path dependency whose corpus directory is not
    /// there is skipped by the reader, so the unpacked copy is what gets read and nothing is
    /// being shadowed — reporting a conflict here would name a corpus nobody reads.
    #[test]
    fn a_path_dependency_that_does_not_resolve_shadows_nothing() {
        let (tmp, _) = shadow_fixture(Some("0000111122223333444455556666777788889999"));
        let root = root_of(&tmp);
        assert_eq!(shadowed(&root).len(), 1, "the fixture must start reported");
        std::fs::remove_dir_all(crate::paths::yidam_corpus_dir(&tmp.path().join("sibling")))
            .unwrap();
        assert!(shadowed(&root).is_empty());
        assert!(
            !resolved(&root)
                .unwrap()
                .iter()
                .any(|d| d.kind == DependencyKind::Path),
            "the reader must agree it is not reading the checkout"
        );
    }

    #[test]
    fn a_name_with_no_unpacked_bundle_is_not_a_shadow() {
        let (tmp, _) = shadow_fixture(Some("0000111122223333444455556666777788889999"));
        let root = root_of(&tmp);
        std::fs::remove_dir_all(crate::paths::tonpa_dir(&root).join("dep")).unwrap();
        assert!(shadowed(&root).is_empty());
    }

    #[test]
    fn a_repository_declaring_nothing_reports_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        assert!(shadowed(tmp.path()).is_empty());
    }

    // ── tonpa.toml (#1616) ────────────────────────────────────────────────────

    /// No file is no dependencies, and is not an error.
    #[test]
    fn an_absent_tonpa_toml_declares_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let config = load_config(&tmp.path().join("tonpa.toml")).unwrap();
        assert!(config.dependencies.is_empty());
    }

    /// A file that is there and does not parse is an error naming the file and the position,
    /// on one line. It used to read as a file declaring nothing.
    #[test]
    fn a_tonpa_toml_that_does_not_parse_is_an_error_naming_the_file() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("tonpa.toml");
        let declared = "[dependencies.dep]\npath = \"../dep\"\n";
        std::fs::write(&path, declared).unwrap();
        assert_eq!(load_config(&path).unwrap().dependencies.len(), 1);

        std::fs::write(&path, format!("{declared}\n[broken\n")).unwrap();
        let e = format!("{:#}", load_config(&path).unwrap_err());
        assert!(e.contains(&path.display().to_string()), "{e}");
        assert!(e.contains("line 4, column "), "{e}");
        assert!(!e.contains('\n'), "{e}");
    }

    /// A path that cannot be read for a reason other than absence is not absence either.
    #[test]
    fn a_tonpa_toml_that_cannot_be_read_is_an_error() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("tonpa.toml");
        std::fs::create_dir(&path).unwrap();
        let e = format!("{:#}", load_config(&path).unwrap_err());
        assert!(e.contains("reading"), "{e}");
    }

    // ── tonpa.lock (#1657) ────────────────────────────────────────────────────

    /// No lock is nothing locked, and is not an error. A lock that does not parse is an
    /// error naming the file and the position on one line, as `tonpa.toml`'s is.
    #[test]
    fn a_tonpa_lock_that_does_not_parse_is_an_error_on_one_line() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("tonpa.lock");
        assert!(load_lock(&path).unwrap().packages.is_empty());

        let locked = "[[package]]\nname = \"dep\"\nurl = \"../dep\"\nsha256 = \"x\"\n";
        std::fs::write(&path, locked).unwrap();
        assert_eq!(load_lock(&path).unwrap().packages.len(), 1);

        std::fs::write(&path, format!("{locked}\n[[package\n")).unwrap();
        let e = format!("{:#}", load_lock(&path).unwrap_err());
        assert!(e.contains(&path.display().to_string()), "{e}");
        assert!(e.contains("line 6, column "), "{e}");
        assert!(!e.contains('\n'), "{e}");
    }

    // ── dependency names (#1986) ──────────────────────────────────────────────

    /// The name is joined onto `.yidam/tonpa/` by every tonpa command, so the table is the
    /// rule: a relative path that stays there, with a first segment tonpa does not keep for
    /// itself. A nested name (`org/up`) is a name, and so is a later dotted segment. A
    /// backslash is refused everywhere, and `tonpa.lock` in any case a folding volume folds.
    #[test]
    fn a_dependency_name_is_a_relative_path_under_the_tonpa_directory() {
        for name in [
            "upstream",
            "org/up",
            "my.dep",
            "org/k.ept",
            "org/kept.",
            "a.b/c",
            "tonpa.locked",
            // Only the first segment is the lock file's: this installs at
            // `.yidam/tonpa/org/tonpa.lock/`, and the name is accepted today.
            "org/tonpa.lock",
        ] {
            assert_eq!(dependency_name_refusal(name), None, "{name:?}");
        }
        for name in [
            "",
            ".",
            "..",
            "../escaped",
            "a/../b",
            "a/./b",
            "/abs",
            "a/",
            "a//b",
            "..\\x",
            ".swap",
            ".swap/x",
            ".hidden",
            ".x",
            ".x/y",
            "org/.kept",
            "a/.b",
            "a/.b/c",
            "a/b/.c",
            "tonpa.lock",
            "tonpa.lock/x",
            "a\\b",
            "a\\..\\b",
            "\\abs",
            "a\\",
            "Tonpa.lock",
            "TONPA.LOCK",
            "TONPA.LOCK/x",
            "tonpa.loc\u{212A}",
        ] {
            assert!(dependency_name_refusal(name).is_some(), "{name:?}");
        }
    }

    /// The reason is true of the segment: tonpa's own for the first, never read for a lower
    /// one (#2000).
    #[test]
    fn a_segment_starting_with_a_dot_is_refused_with_the_reason_for_its_depth() {
        assert_eq!(
            dependency_name_refusal(".x/y"),
            Some("a name starting with a dot is reserved for tonpa itself")
        );
        for name in ["org/.kept", "a/.b/c", "a/b/.c"] {
            let why = dependency_name_refusal(name).unwrap();
            assert!(why.contains("never read as a dependency"), "{name}: {why}");
        }
    }

    /// A refused name written in `tonpa.toml` by hand fails the loader, naming the file and
    /// the name on one line, as a file that does not parse does. A nested name still loads.
    #[test]
    fn a_tonpa_toml_declaring_a_refused_name_is_an_error_on_one_line() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("tonpa.toml");
        std::fs::write(
            &path,
            "[dependencies.\"org/up\"]\nurl = \"http://x/b.yiz\"\n",
        )
        .unwrap();
        assert!(load_config(&path)
            .unwrap()
            .dependencies
            .contains_key("org/up"));

        std::fs::write(&path, "[dependencies.\"..\"]\nurl = \"http://x/b.yiz\"\n").unwrap();
        let e = format!("{:#}", load_config(&path).unwrap_err());
        assert!(e.contains(&path.display().to_string()), "{e}");
        assert!(e.contains("'..'"), "{e}");
        assert!(!e.contains('\n'), "{e}");

        // A dot below the first segment is refused where it is read too (#2000).
        std::fs::write(
            &path,
            "[dependencies.\"org/.kept\"]\nurl = \"http://x/b.yiz\"\n",
        )
        .unwrap();
        let e = format!("{:#}", load_config(&path).unwrap_err());
        assert!(e.contains(&path.display().to_string()), "{e}");
        assert!(e.contains("'org/.kept'"), "{e}");
        assert!(!e.contains('\n'), "{e}");
    }

    /// The same for a package in `tonpa.lock`.
    #[test]
    fn a_tonpa_lock_naming_a_refused_package_is_an_error_on_one_line() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("tonpa.lock");
        let locked =
            |name: &str| format!("[[package]]\nname = \"{name}\"\nurl = \"u\"\nsha256 = \"x\"\n");
        std::fs::write(&path, locked("org/up")).unwrap();
        assert_eq!(load_lock(&path).unwrap().packages[0].name, "org/up");

        std::fs::write(&path, locked(".swap")).unwrap();
        let e = format!("{:#}", load_lock(&path).unwrap_err());
        assert!(e.contains(&path.display().to_string()), "{e}");
        assert!(e.contains("'.swap'"), "{e}");
        assert!(!e.contains('\n'), "{e}");

        std::fs::write(&path, locked("org/.kept")).unwrap();
        let e = format!("{:#}", load_lock(&path).unwrap_err());
        assert!(e.contains(&path.display().to_string()), "{e}");
        assert!(e.contains("'org/.kept'"), "{e}");
        assert!(!e.contains('\n'), "{e}");
    }

    // ── overlapping dependency names (#1991) ──────────────────────────────────

    /// Two names overlap when one is a strict prefix of the other by whole segments, compared
    /// in Unicode lowercase (#1994), in either order.
    #[test]
    fn two_dependency_names_overlap_when_one_is_a_segment_prefix_of_the_other() {
        for (a, b, overlap) in [
            ("a", "a/b", true),
            ("a", "a/b/c", true),
            ("a/b", "a/b/c", true),
            ("org/up", "org/up/x", true),
            ("a", "ab", false),
            ("a", "a-b", false),
            ("a/b", "a/c", false),
            ("a/b", "a/bc", false),
            ("a/b", "ab", false),
            ("a", "b/a", false),
            ("a", "a", false),
            ("a/b", "a/b", false),
            // Folded (#1994): a name is inside another that differs from its first segments
            // only in letter case, at any depth, ASCII or not.
            ("a", "A/b", true),
            ("A", "a/b", true),
            ("org/up", "Org/up/x", true),
            ("org/UP", "Org/up/x/y", true),
            ("é", "É/x", true),
            ("Org/x", "org/y", false),
            ("é", "Éx/y", false),
            // Folding to one name is the same directory, not one inside the other.
            ("up", "Up", false),
            ("org/up", "Org/UP", false),
        ] {
            assert_eq!(dependency_names_overlap(a, b), overlap, "{a:?} {b:?}");
            assert_eq!(dependency_names_overlap(b, a), overlap, "{b:?} {a:?}");
        }
    }

    /// Two names differ only in letter case when they are one name in Unicode lowercase and are
    /// not identical, in either order (#1994).
    #[test]
    fn two_dependency_names_differ_only_in_case_when_they_fold_to_one() {
        for (a, b, same) in [
            ("up", "Up", true),
            ("up", "UP", true),
            ("org/up", "Org/UP", true),
            ("org/up/x", "ORG/up/X", true),
            ("é", "É", true),
            // U+212A KELVIN SIGN lowercases to `k`.
            ("k", "\u{212A}", true),
            ("up", "up", false),
            ("org/up", "org/up", false),
            ("up", "Up/x", false),
            ("Org/x", "org/y", false),
            ("up", "upx", false),
            // Normalization is not compared: a precomposed `é` and `e` with U+0301.
            ("\u{e9}", "e\u{301}", false),
        ] {
            assert_eq!(
                dependency_names_differ_only_in_case(a, b),
                same,
                "{a:?} {b:?}"
            );
            assert_eq!(
                dependency_names_differ_only_in_case(b, a),
                same,
                "{b:?} {a:?}"
            );
        }
    }

    /// A `tonpa.toml` declaring two names that differ only in letter case fails the loader on
    /// one line naming the file and both names, in exact order; one declaring a name inside
    /// another that differs in case fails as an overlap, the outer first although an exact
    /// sort puts it second (#1994). Two directories under one parent still load.
    #[test]
    fn a_tonpa_toml_declaring_names_that_differ_only_in_case_is_an_error_on_one_line() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("tonpa.toml");
        let declared = |names: &[&str]| {
            names
                .iter()
                .map(|n| format!("[dependencies.\"{n}\"]\nurl = \"http://x/a.yiz\"\n"))
                .collect::<String>()
        };
        std::fs::write(&path, declared(&["Org/x", "org/y"])).unwrap();
        assert_eq!(load_config(&path).unwrap().dependencies.len(), 2);

        std::fs::write(&path, declared(&["up", "b", "Up"])).unwrap();
        let e = format!("{:#}", load_config(&path).unwrap_err());
        assert_eq!(
            e,
            format!(
                "{}: dependency names 'Up' and 'up' differ only in letter case: on a disk that \
                 folds case they install in one directory",
                path.display()
            )
        );

        std::fs::write(&path, declared(&["A/b", "a"])).unwrap();
        let e = format!("{:#}", load_config(&path).unwrap_err());
        assert_eq!(
            e,
            format!(
                "{}: dependency names 'a' and 'A/b' overlap: 'A/b' installs inside the \
                 directory of 'a'",
                path.display()
            )
        );
    }

    /// The same for two packages in `tonpa.lock`, below the first segment. One name repeated
    /// exactly is not this check's business.
    #[test]
    fn a_tonpa_lock_naming_packages_that_differ_only_in_case_is_an_error_on_one_line() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("tonpa.lock");
        let locked =
            |name: &str| format!("[[package]]\nname = \"{name}\"\nurl = \"u\"\nsha256 = \"x\"\n");
        std::fs::write(&path, format!("{}{}", locked("org/up"), locked("org/up"))).unwrap();
        assert_eq!(load_lock(&path).unwrap().packages.len(), 2);

        std::fs::write(&path, format!("{}{}", locked("org/up"), locked("Org/UP"))).unwrap();
        let e = format!("{:#}", load_lock(&path).unwrap_err());
        assert_eq!(
            e,
            format!(
                "{}: dependency names 'Org/UP' and 'org/up' differ only in letter case: on a \
                 disk that folds case they install in one directory",
                path.display()
            )
        );

        std::fs::write(&path, format!("{}{}", locked("Org/up/x"), locked("org/up"))).unwrap();
        let e = format!("{:#}", load_lock(&path).unwrap_err());
        assert_eq!(
            e,
            format!(
                "{}: dependency names 'org/up' and 'Org/up/x' overlap: 'Org/up/x' installs \
                 inside the directory of 'org/up'",
                path.display()
            )
        );
    }

    /// A `tonpa.toml` declaring two overlapping names fails the loader on one line naming the
    /// file and both names, the outer first, whatever form each dependency takes. Names that
    /// only share a leading string still load.
    #[test]
    fn a_tonpa_toml_declaring_overlapping_names_is_an_error_on_one_line() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("tonpa.toml");
        std::fs::write(
            &path,
            "[dependencies.a]\nurl = \"http://x/a.yiz\"\n\
             [dependencies.ab]\nurl = \"http://x/ab.yiz\"\n\
             [dependencies.\"a-b/c\"]\nurl = \"http://x/c.yiz\"\n",
        )
        .unwrap();
        assert_eq!(load_config(&path).unwrap().dependencies.len(), 3);

        for inner in [
            "url = \"http://x/b.yiz\"",
            "path = \"../b\"",
            "path = \"../b\"\nrev = \"0123456789abcdef0123456789abcdef01234567\"",
        ] {
            // The inner name first in the file: the message is sorted, not in file order.
            std::fs::write(
                &path,
                format!(
                    "[dependencies.\"a/b\"]\n{inner}\n\
                     [dependencies.ab]\nurl = \"http://x/ab.yiz\"\n\
                     [dependencies.a]\nurl = \"http://x/a.yiz\"\n"
                ),
            )
            .unwrap();
            let e = format!("{:#}", load_config(&path).unwrap_err());
            assert_eq!(
                e,
                format!(
                    "{}: dependency names 'a' and 'a/b' overlap: 'a/b' installs inside the \
                     directory of 'a'",
                    path.display()
                ),
                "{inner}"
            );
        }
    }

    /// The same for two packages in `tonpa.lock`.
    #[test]
    fn a_tonpa_lock_naming_overlapping_packages_is_an_error_on_one_line() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("tonpa.lock");
        let locked =
            |name: &str| format!("[[package]]\nname = \"{name}\"\nurl = \"u\"\nsha256 = \"x\"\n");
        std::fs::write(&path, format!("{}{}", locked("org/up"), locked("org/upx"))).unwrap();
        assert_eq!(load_lock(&path).unwrap().packages.len(), 2);

        std::fs::write(
            &path,
            format!("{}{}{}", locked("org/up/x"), locked("b"), locked("org")),
        )
        .unwrap();
        let e = format!("{:#}", load_lock(&path).unwrap_err());
        assert_eq!(
            e,
            format!(
                "{}: dependency names 'org' and 'org/up/x' overlap: 'org/up/x' installs inside \
                 the directory of 'org'",
                path.display()
            )
        );
    }

    // ── the names tonpa.lock holds (#1995) ────────────────────────────────────

    /// A copy under `.yidam/tonpa/` at `rel`: a `manifest.yml` and an empty `corpus/`.
    fn unpacked_at(tonpa: &Path, rel: &str) {
        let dir = tonpa.join(rel);
        std::fs::create_dir_all(dir.join("corpus")).unwrap();
        std::fs::write(dir.join("manifest.yml"), "name: x\n").unwrap();
    }

    /// A `tonpa.lock` naming `names`, each a fetched bundle, or a pinned path where `pinned`.
    fn lock_naming(root: &Path, names: &[&str], pinned: bool) {
        let rev = if pinned { "rev = \"abc1234\"\n" } else { "" };
        let body: String = names
            .iter()
            .map(|n| {
                format!(
                    "[[package]]\nname = \"{n}\"\nurl = \"http://127.0.0.1:1/{n}.yiz\"\n\
                     sha256 = \"00\"\n{rev}\n"
                )
            })
            .collect();
        let path = crate::paths::tonpa_lock_path(root);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    }

    fn names(root: &Path) -> Vec<(String, PathBuf, DependencyKind)> {
        resolved(root)
            .unwrap()
            .into_iter()
            .map(|d| (d.name, d.corpus_dir, d.kind))
            .collect()
    }

    /// A copy the lock names is read from its `corpus/`, under the name the lock holds, nested
    /// or not.
    #[test]
    fn resolved_reads_a_copy_the_lock_names_at_any_depth() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("me");
        let tonpa = crate::paths::tonpa_dir(&root);
        for rel in ["up", "org/up", "a/b/c"] {
            unpacked_at(&tonpa, rel);
        }
        lock_naming(&root, &["up", "org/up", "a/b/c"], false);
        assert_eq!(
            names(&root),
            vec![
                (
                    "a/b/c".to_string(),
                    tonpa.join("a/b/c").join("corpus"),
                    DependencyKind::Fetched
                ),
                (
                    "org/up".to_string(),
                    tonpa.join("org/up").join("corpus"),
                    DependencyKind::Fetched
                ),
                (
                    "up".to_string(),
                    tonpa.join("up").join("corpus"),
                    DependencyKind::Fetched
                ),
            ]
        );
    }

    /// A copy the lock does not name is not read, plain or nested, whatever it holds; nor is
    /// a copy inside one the lock names.
    #[test]
    fn resolved_does_not_read_a_copy_the_lock_does_not_name() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("me");
        let tonpa = crate::paths::tonpa_dir(&root);
        for rel in ["up", "stray", "org/stray", "up/inner"] {
            unpacked_at(&tonpa, rel);
        }
        lock_naming(&root, &["up"], false);
        let found: Vec<String> = names(&root).into_iter().map(|(n, _, _)| n).collect();
        assert_eq!(found, ["up"]);

        std::fs::remove_file(crate::paths::tonpa_lock_path(&root)).unwrap();
        assert!(names(&root).is_empty(), "no lock, nothing fetched");
    }

    /// The name is the lock's spelling. On a disk that folds case the copy for `org/y` sits in
    /// the `Org/` directory `Org/x` created, and is read as `org/y` (#1999). On a disk that
    /// does not fold case the same steps put it in `org/`, so the assertion holds on both.
    #[test]
    fn resolved_names_a_copy_by_the_lock_not_by_the_disk() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("me");
        let tonpa = crate::paths::tonpa_dir(&root);
        unpacked_at(&tonpa, "Org/x");
        unpacked_at(&tonpa, "org/y");
        lock_naming(&root, &["Org/x", "org/y"], false);
        let found: Vec<String> = names(&root).into_iter().map(|(n, _, _)| n).collect();
        assert_eq!(found, ["Org/x", "org/y"]);
    }

    /// A locked package with no copy on disk is skipped, not an error: whether it is
    /// installed is `tonpa verify`'s and `doctor`'s question.
    #[test]
    fn resolved_skips_a_locked_package_with_no_copy() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("me");
        let tonpa = crate::paths::tonpa_dir(&root);
        unpacked_at(&tonpa, "up");
        std::fs::create_dir_all(tonpa.join("emptied")).unwrap();
        lock_naming(&root, &["up", "gone", "emptied"], false);
        let found: Vec<String> = names(&root).into_iter().map(|(n, _, _)| n).collect();
        assert_eq!(found, ["up"]);
    }

    /// No lock at all is no fetched dependencies, and the path dependencies are still read.
    #[test]
    fn a_missing_lock_gives_the_path_dependencies_only() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("me");
        unpacked_at(&crate::paths::tonpa_dir(&root), "up");
        let sibling = tmp.path().join("sib");
        std::fs::create_dir_all(crate::paths::yidam_corpus_dir(&sibling)).unwrap();
        std::fs::write(
            crate::paths::tonpa_config_path(&root),
            "[dependencies.sib]\npath = \"../sib\"\n",
        )
        .unwrap();
        assert_eq!(
            names(&root),
            vec![(
                "sib".to_string(),
                crate::paths::yidam_corpus_dir(&root.join("../sib")),
                DependencyKind::Path
            )]
        );
    }

    /// A lock that does not parse, and one naming a refused package, are each an error on one
    /// line naming `tonpa.lock`, not an empty set.
    #[test]
    fn a_lock_that_does_not_load_is_an_error_naming_it() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("me");
        unpacked_at(&crate::paths::tonpa_dir(&root), "up");
        lock_naming(&root, &["up"], false);
        let lock = crate::paths::tonpa_lock_path(&root);
        for text in [
            "[[package]\nname = \"up\"\n".to_string(),
            "[[package]]\nname = \"../up\"\nurl = \"u\"\nsha256 = \"00\"\n".to_string(),
        ] {
            std::fs::write(&lock, &text).unwrap();
            let e = format!("{:#}", resolved(&root).unwrap_err());
            assert_eq!(e.lines().count(), 1, "{e}");
            assert!(e.contains("tonpa.lock"), "{e}");
        }
    }

    /// A `tonpa.toml` declaring a live path dependency, under `tmp/me`, beside `tmp/sib`.
    fn declaring_a_path(tmp: &tempfile::TempDir) -> PathBuf {
        let root = tmp.path().join("me");
        std::fs::create_dir_all(crate::paths::tonpa_dir(&root)).unwrap();
        std::fs::create_dir_all(crate::paths::yidam_corpus_dir(&tmp.path().join("sib"))).unwrap();
        std::fs::write(
            crate::paths::tonpa_config_path(&root),
            "[dependencies.sib]\npath = \"../sib\"\n",
        )
        .unwrap();
        root
    }

    /// A `tonpa.toml` that loads still resolves its path dependency (#2003).
    #[test]
    fn a_tonpa_toml_that_loads_resolves_its_path_dependency() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = declaring_a_path(&tmp);
        let found: Vec<String> = names(&root).into_iter().map(|(n, _, _)| n).collect();
        assert_eq!(found, ["sib"]);
    }

    /// A `tonpa.toml` that does not parse, and one declaring a refused name, are each an
    /// error on one line naming `tonpa.toml`, as the lock's is, not an answer without its
    /// path dependencies (#2003).
    #[test]
    fn a_tonpa_toml_that_does_not_load_is_an_error_naming_it() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = declaring_a_path(&tmp);
        let config = crate::paths::tonpa_config_path(&root);
        for text in [
            "[dependencies.sib]\npath = \"../sib\"\n\n[broken\n",
            "[dependencies.\".sib\"]\npath = \"../sib\"\n",
        ] {
            std::fs::write(&config, text).unwrap();
            let e = format!("{:#}", resolved(&root).unwrap_err());
            assert_eq!(e.lines().count(), 1, "{e}");
            assert!(e.contains(&config.display().to_string()), "{e}");
        }
    }

    /// No `tonpa.toml` at all is nothing declared, and is not an error (#2003).
    #[test]
    fn a_missing_tonpa_toml_resolves_nothing() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = declaring_a_path(&tmp);
        std::fs::remove_file(crate::paths::tonpa_config_path(&root)).unwrap();
        assert!(resolved(&root).unwrap().is_empty());
    }

    /// A live path dependency wins over a locked copy of exactly the same name, and only of
    /// exactly that name: `Up` is a different name from `up` here.
    #[test]
    fn a_path_dependency_wins_over_a_locked_copy_of_the_same_name() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("me");
        let tonpa = crate::paths::tonpa_dir(&root);
        unpacked_at(&tonpa, "org/up");
        unpacked_at(&tonpa, "org/down");
        lock_naming(&root, &["org/up", "org/down"], false);
        let sibling = tmp.path().join("sib");
        std::fs::create_dir_all(crate::paths::yidam_corpus_dir(&sibling)).unwrap();
        std::fs::write(
            crate::paths::tonpa_config_path(&root),
            "[dependencies.\"org/up\"]\npath = \"../sib\"\n",
        )
        .unwrap();
        assert_eq!(
            names(&root),
            vec![
                (
                    "org/down".to_string(),
                    tonpa.join("org/down").join("corpus"),
                    DependencyKind::Fetched
                ),
                (
                    "org/up".to_string(),
                    crate::paths::yidam_corpus_dir(&root.join("../sib")),
                    DependencyKind::Path
                ),
            ]
        );

        std::fs::write(
            crate::paths::tonpa_config_path(&root),
            "[dependencies.\"Org/up\"]\npath = \"../sib\"\n",
        )
        .unwrap();
        let kinds: Vec<(String, DependencyKind)> =
            names(&root).into_iter().map(|(n, _, k)| (n, k)).collect();
        assert_eq!(
            kinds,
            vec![
                ("Org/up".to_string(), DependencyKind::Path),
                ("org/down".to_string(), DependencyKind::Fetched),
                ("org/up".to_string(), DependencyKind::Fetched),
            ]
        );
    }

    /// A pinned path dependency is read from its materialised copy, which the lock names with
    /// a `rev`, and not from the sibling's working tree.
    #[test]
    fn a_pinned_path_dependency_is_read_from_its_locked_copy() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("me");
        let tonpa = crate::paths::tonpa_dir(&root);
        unpacked_at(&tonpa, "pin");
        lock_naming(&root, &["pin"], true);
        let sibling = tmp.path().join("sib");
        std::fs::create_dir_all(crate::paths::yidam_corpus_dir(&sibling)).unwrap();
        std::fs::write(
            crate::paths::tonpa_config_path(&root),
            "[dependencies.pin]\npath = \"../sib\"\nrev = \"abc1234\"\n",
        )
        .unwrap();
        assert_eq!(
            names(&root),
            vec![(
                "pin".to_string(),
                tonpa.join("pin").join("corpus"),
                DependencyKind::Fetched
            )]
        );
    }

    /// [`sha256_hex`] is the digest every lock hash, receipt field and vault key is written in
    /// (#1867), and each of those is compared against a value an earlier binary wrote. So it
    /// is pinned to the published vectors, not to its own output: the empty input, `abc`, and
    /// a 1000-byte input that spans several 64-byte blocks.
    #[test]
    fn the_one_digest_matches_the_published_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex("x".repeat(1000).as_bytes()),
            "44f8354494a5ba03ba1792a8d3e9c534c47a9181980fde7a3f44b06ef2ae7c7f"
        );
    }

    /// `tonpa.lock` refuses two names that share a directory, but not one name written twice:
    /// that lock loads, and its package is read once.
    #[test]
    fn a_name_the_lock_holds_twice_is_read_once() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("me");
        let tonpa = crate::paths::tonpa_dir(&root);
        unpacked_at(&tonpa, "up");
        unpacked_at(&tonpa, "org/up");
        lock_naming(&root, &["up", "org/up", "up"], false);
        let lock = load_lock(&crate::paths::tonpa_lock_path(&root)).unwrap();
        assert_eq!(
            lock.packages.len(),
            3,
            "the lock itself loads with the repeat"
        );
        let found: Vec<String> = names(&root).into_iter().map(|(n, _, _)| n).collect();
        assert_eq!(found, ["org/up", "up"]);
    }

    /// Every `tonpa.toml` table refuses a key it does not know (#2246): `tagg = "v1"` used to
    /// leave a dependency unpinned without a word.
    #[test]
    fn every_tonpa_table_refuses_an_unknown_key() {
        for text in [
            "zz_probe = 1\n",
            "[package]\nname = \"p\"\nzz_probe = 1\n",
            "[dependencies.up]\ngithub = \"o/r\"\nzz_probe = 1\n",
            "[index]\nzz_probe = 1\n",
        ] {
            let err = toml::from_str::<TonpaConfig>(text)
                .expect_err(text)
                .to_string();
            assert!(err.contains("zz_probe"), "{text}: {err}");
        }
    }

    /// Each is refused before the destination is made, so nothing is left to clean up.
    #[test]
    fn a_bundle_that_claims_more_than_it_sent_writes_nothing() {
        use crate::archive::hostile;
        let tmp = tempfile::TempDir::new().unwrap();
        let dest = tmp.path().join("dep");
        for archive in [
            hostile::sparse(1 << 30),
            hostile::long_name(1 << 20),
            hostile::pax_size(),
        ] {
            assert!(extract_bundle(&archive, &dest).is_err());
            assert!(unpacked_matches_archive(&archive, &dest).is_err());
            assert!(!dest.exists());
        }
    }
}

/// This file's keys, for the public roster: see `src/file_keys.rs`.
#[cfg(test)]
pub(crate) mod keys {
    use super::*;
    use crate::file_keys::File;
    use crate::tiers::Kind as Key;

    const FULL: &str = r#"
[package]
name = "ohio"

[dependencies.up]
url = "https://e.org/up.yiz"
github = "org/up"
tag = "v1"
path = "../up"
rev = "0123abc"
export = "exports/a.json"
remote = "https://e.org/up.git"

[index]
merge_imported_index = true
"#;

    pub(crate) fn file() -> File {
        File::toml::<TonpaConfig>(Key::Tonpa, ".yidam/tonpa.toml", FULL).reader(
            "parse_config",
            |text| {
                let read = parse_config(Path::new("tonpa.toml"), text, &PinAt::Nowhere);
                drop(read.expect("it parses"));
            },
        )
    }
}
