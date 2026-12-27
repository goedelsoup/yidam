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

pub fn save_lock(lock: &LockFile, path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        crate::deps::refuse_linked(parent, LOCK_FILE)?;
        std::fs::create_dir_all(parent)?;
    }
    let text = toml::to_string_pretty(lock).context("serialising tonpa.lock")?;
    std::fs::write(path, text)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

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
