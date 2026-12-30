use anyhow::{bail, Context, Result};
use std::path::Path;

// ── tonpa.toml ────────────────────────────────────────────────────────────────

// The config shapes live in `crate::deps`, not here. They were defined in this module when
// only the fetching commands read them; the read layer needs them too, and two definitions of
// "what this repository depends on" is exactly the drift this repository keeps finding in
// other people's code. The loader moved with them (#1616): this module's strict one and the
// read layer's lenient one were two answers to whether a file that does not parse declares
// anything.
pub use crate::deps::{load_config, Dependency, TonpaConfig};

// ── tonpa.lock ────────────────────────────────────────────────────────────────

// The same move, one section later, for the same reason. `doctor` reads the lock to say
// whether the corpora arrived, and it has to do that in a build where `cmd::tonpa` does not
// exist — the module is gated on the `tonpa` feature, and reading a file and hashing it are
// not. Writing the lock is still a fetching concern and stays below.
pub use crate::deps::{load_lock, LockFile, LockedPackage};

// ── helpers ───────────────────────────────────────────────────────────────────

pub fn resolve_url(dep: &Dependency) -> Result<String> {
    if let Some(url) = &dep.url {
        return Ok(url.clone());
    }
    if let Some(github) = &dep.github {
        let base = github_base(&crate::env::Env::process())?;
        // A declaration without a `tag` was written before `add` read one (#2327). It still
        // resolves to the moving address it was locked at; `status` names it, and `update`
        // writes its tag.
        return Ok(match dep.tag.as_deref() {
            None | Some("latest") => github_latest_url(&base, github),
            Some(tag) => github_asset_url(&base, github, tag),
        });
    }
    if let Some(path) = &dep.path {
        bail!("local path dependencies not yet supported: {path}");
    }
    bail!("dependency must specify at least one of: url, github, path");
}

/// The host an `org/repo` dependency resolves against: `YIDAM_GITHUB_URL`, else GitHub's, with
/// no trailing slash.
pub fn github_base(env: &crate::env::Env) -> Result<String> {
    let var = &crate::env::GITHUB_URL;
    let base = env
        .string(var)?
        .unwrap_or_else(|| var.default.unwrap_or("https://github.com").to_string());
    Ok(base.trim_end_matches('/').to_string())
}

/// The address GitHub answers with a redirect to the latest release's asset. It serves other
/// bytes after every release, so it is asked for a tag and never locked (#2327).
pub fn github_latest_url(base: &str, github: &str) -> String {
    format!("{base}/{github}/releases/latest/download/bundle.yiz")
}

/// One release's asset: the address that keeps serving the same bytes.
pub fn github_asset_url(base: &str, github: &str, tag: &str) -> String {
    format!("{base}/{github}/releases/download/{tag}/bundle.yiz")
}

/// The name an `org/repo` dependency is added under when `--name` is not given: the repository.
///
/// Not [`name_from_url`]: on a tagged address that finds the tag, and every dependency added at
/// `v1.0.0` would be called `v1.0.0`.
pub fn github_name(github: &str) -> String {
    github
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|s| !s.is_empty())
        .unwrap_or("unknown")
        .to_string()
}

/// Why `export` is refused on a dependency that is not a pinned path (RFC-0063 §1). One
/// sentence for `add`, `install` and `update`, so the three cannot drift.
pub fn export_refusal(dep: &Dependency, export: &str) -> String {
    if dep.is_live_path() {
        format!(
            "export `{export}` needs a pinned path dependency\n  a working tree has no commit \
             to read the export at; pin it with `<path>@<commit>`"
        )
    } else {
        format!(
            "export `{export}` needs a pinned path dependency\n  a fetched bundle's export \
             belongs in its manifest, and tonpa reads none there"
        )
    }
}

/// Derive a package name from a URL when the user doesn't supply --name.
pub fn name_from_url(url: &str) -> String {
    // "https://github.com/org/my-repo/releases/.../bundle.yiz" → "my-repo"
    url.trim_end_matches('/')
        .rsplit('/')
        .find(|s| !s.is_empty() && *s != "bundle.yiz" && *s != "download" && *s != "latest")
        .unwrap_or("unknown")
        .trim_end_matches(".yiz")
        .to_string()
}

// ── I/O ───────────────────────────────────────────────────────────────────────

/// The lock's name in `.yidam/tonpa/`, as [`crate::paths::tonpa_lock_path`] spells it.
pub(super) const LOCK_FILE: &str = "tonpa.lock";

pub fn save_config(config: &TonpaConfig, path: &Path) -> Result<()> {
    crate::deps::refuse_linked_config(path)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let text = toml::to_string_pretty(config).context("serialising tonpa.toml")?;
    std::fs::write(path, text)?;
    Ok(())
}

/// Write the lock whole, and say whether it was written.
///
/// One that holds a key this binary does not know is never written (#3282). Where `lock` has the
/// entries it already holds, there is nothing to write, and the answer is `false`. Otherwise it is
/// [`refuse_unknown_keys`]'s error.
pub fn save_lock(lock: &LockFile, path: &Path) -> Result<bool> {
    if let Some(parent) = path.parent() {
        crate::deps::refuse_linked(parent, LOCK_FILE)?;
        std::fs::create_dir_all(parent)?;
    }
    if let Err(why) = refuse_unknown_keys(path) {
        return match same_entries(lock, &load_lock(path)?) {
            true => Ok(false),
            false => Err(why),
        };
    }
    let text = toml::to_string_pretty(lock).context("serialising tonpa.lock")?;
    crate::whole_file::write_whole(path, &text)
        .with_context(|| format!("writing {}", path.display()))?;
    Ok(true)
}

/// Whether two locks hold the same entries, in any order: a reinstalled one moves to the end.
fn same_entries(a: &LockFile, b: &LockFile) -> bool {
    a.packages.len() == b.packages.len() && a.packages.iter().all(|p| b.packages.contains(p))
}

/// Refuse to rewrite a lock that holds a key this binary does not know (#3282): the write would
/// drop it.
///
/// Asked by a command that will change an entry, before it fetches or deletes anything. Reading
/// such a lock goes on, for the reason [`LockedPackage::rev`] gives.
pub(super) fn refuse_unknown_keys(path: &Path) -> Result<()> {
    let text = match std::fs::read_to_string(path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    let held: toml::Table = toml::from_str(&text)
        .map_err(|e| anyhow::anyhow!("{}", crate::deps::toml_error(&text, &e)))
        .with_context(|| format!("parsing {}", path.display()))?;
    let mut unknown = crate::record_format::UnknownKeys::new(".yidam/tonpa/tonpa.lock");
    unknown.note::<LockFile>("", held.keys().map(String::as_str));
    let packages = held.get("package").and_then(toml::Value::as_array);
    for package in packages.into_iter().flatten().filter_map(|p| p.as_table()) {
        unknown.note::<LockedPackage>("package.", package.keys().map(String::as_str));
    }
    // `<root>/.yidam/tonpa/tonpa.lock`, whose root may be the empty path.
    let root = path.ancestors().nth(3).unwrap_or(Path::new(""));
    let pin = crate::newer::PinAt::Disk(root.to_path_buf());
    unknown
        .refuse()
        .map_err(|e| crate::newer::explain(e.into(), &pin))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #3282: replaced whole, so a second name for the old file still holds all of it.
    #[test]
    fn a_lock_is_replaced_and_not_written_over() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = crate::paths::tonpa_lock_path(tmp.path());
        crate::deps::test_lock::lock(tmp.path(), &["alpha"]);
        let old = tmp.path().join("old");
        std::fs::hard_link(&path, &old).unwrap();
        let before = std::fs::read_to_string(&old).unwrap();
        assert!(save_lock(&LockFile::default(), &path).unwrap());
        assert_eq!(std::fs::read_to_string(&old).unwrap(), before);
        assert!(load_lock(&path).unwrap().packages.is_empty());
    }

    #[test]
    fn a_github_dependency_is_named_for_its_repository_not_its_tag() {
        assert_eq!(github_name("acme/property"), "property");
        assert_eq!(github_name("acme/property/"), "property");
        let tagged = github_asset_url("https://github.com", "acme/property", "v1.2.0");
        assert_eq!(
            name_from_url(&tagged),
            "v1.2.0",
            "the reason github_name exists"
        );
    }

    #[test]
    fn the_github_host_is_read_without_a_trailing_slash() {
        use crate::env::Env;
        assert_eq!(github_base(&Env::default()).unwrap(), "https://github.com");
        let env = Env::of(&[("YIDAM_GITHUB_URL", " https://ghe.example/ ")]);
        assert_eq!(github_base(&env).unwrap(), "https://ghe.example");
    }

    #[test]
    fn a_tagless_declaration_still_resolves_to_the_address_it_was_locked_at() {
        let dep = Dependency {
            github: Some("acme/property".into()),
            ..Default::default()
        };
        assert!(resolve_url(&dep)
            .unwrap()
            .ends_with("/acme/property/releases/latest/download/bundle.yiz"));
    }
}
