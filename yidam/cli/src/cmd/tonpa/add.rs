use anyhow::{bail, Result};
use std::path::Path;

use super::config::{
    load_config, load_lock, name_from_url, resolve_url, save_config, save_lock, Dependency,
    LockFile, TonpaConfig,
};
use super::install::install_package;

/// The repository a `.yidam/tonpa` directory belongs to — the root `yidam tonpa` was given
/// (`--root`, `YIDAM_ROOT`, or the working directory), recovered from the path it built.
fn root_of(tonpa_dir: &Path) -> std::path::PathBuf {
    tonpa_dir
        .parent()
        .and_then(Path::parent)
        .map_or_else(|| std::path::PathBuf::from("."), Path::to_path_buf)
}

/// Where a path dependency's corpus should be, relative to the current repository.
fn repo_root_of(tonpa_dir: &Path, rel: &str) -> std::path::PathBuf {
    crate::paths::yidam_corpus_dir(&root_of(tonpa_dir).join(rel))
}

pub async fn cmd_add(
    source: &str,
    name_override: Option<&str>,
    export: Option<&str>,
    tonpa_dir: &Path,
    config_path: &Path,
    lock_path: &Path,
) -> Result<()> {
    let mut config = load_config(config_path)?;
    let mut lock = load_lock(lock_path)?;

    let mut dep = parse_source(source)?;
    // An export is read at a commit, so only a pinned path has one (RFC-0063 §1).
    if let Some(export) = export {
        if dep.pinned_path().is_none() {
            bail!("{}", super::config::export_refusal(&dep, export));
        }
        dep.export = Some(export.to_string());
    }

    // A path dependency is declared, not installed. There is nothing to fetch and nothing
    // worth hashing: the lock file records what a bundle *was* at a moment, and a working
    // tree that changes under you has no such moment. It stays out of the lock, and
    // `tonpa status` reports it as unpinned rather than as missing.
    if let Some(rel) = dep.path.clone() {
        let name = name_override
            .map(str::to_string)
            .or_else(|| {
                Path::new(rel.trim_end_matches('/'))
                    .file_name()
                    .map(|s| s.to_string_lossy().into_owned())
            })
            .unwrap_or_else(|| rel.clone());
        refuse_name(&name)?;

        if config.dependencies.contains_key(&name) {
            bail!("dependency '{name}' already declared — remove it first with `yidam tonpa remove {name}`");
        }
        refuse_overlap(&name, &config, &lock)?;

        // A pinned path is checked at its commit instead, by `materialize`: the working tree
        // may have moved on, or be mid-rewrite, and neither is the pin's business.
        let corpus = repo_root_of(tonpa_dir, &rel);
        if dep.rev.is_none() && !corpus.is_dir() {
            bail!(
                "no corpus at {}\n  a path dependency points at a yidam repository; expected \
                 {rel}/.yidam/corpus/ to exist",
                corpus.display()
            );
        }

        // Pinned: resolve the commit, write the corpus as it stood there, and lock it.
        if let Some(rev) = dep.rev.clone() {
            let sibling = root_of(tonpa_dir).join(&rel);
            let sha = super::pinned::resolve(&sibling, &rev)?;
            println!("Adding {name} at {sha}");
            let locked = super::pinned::materialize(
                &name,
                &rel,
                &sibling,
                &sha,
                dep.export.as_deref(),
                tonpa_dir,
                None,
            )?;
            let dep = Dependency {
                rev: Some(sha.clone()),
                ..dep
            };
            config.dependencies.insert(name.clone(), dep);
            lock.packages.retain(|p| p.name != name);
            lock.packages.push(locked);
            save_config(&config, config_path)?;
            save_lock(&lock, lock_path)?;
            println!(
                "Added '{name}' -> {rel} @ {} (path dependency, pinned) — commit \
                 .yidam/tonpa.toml and .yidam/tonpa/tonpa.lock",
                &sha[..12.min(sha.len())]
            );
            return Ok(());
        }

        config.dependencies.insert(name.clone(), dep);
        save_config(&config, config_path)?;
        println!("Added '{name}' -> {rel} (path dependency, not locked)");
        println!("Commit .yidam/tonpa.toml");
        return Ok(());
    }

    let url = resolve_url(&dep)?;
    let name = name_override
        .map(|s| s.to_string())
        .unwrap_or_else(|| name_from_url(&url));
    refuse_name(&name)?;

    if config.dependencies.contains_key(&name) {
        bail!("dependency '{name}' already declared — use `yidam tonpa update {name}` to refresh");
    }
    refuse_overlap(&name, &config, &lock)?;

    println!("Adding {name}");
    let locked = install_package(&name, &url, tonpa_dir, None).await?;

    config.dependencies.insert(name.clone(), dep);
    lock.packages.retain(|p| p.name != name);
    lock.packages.push(locked);

    save_config(&config, config_path)?;
    save_lock(&lock, lock_path)?;

    println!("Added '{name}' — commit .yidam/tonpa.toml and .yidam/tonpa/tonpa.lock");
    Ok(())
}

/// Refuse a name every tonpa command would join onto `.yidam/tonpa/` somewhere else (#1986),
/// before anything is fetched, resolved or written.
fn refuse_name(name: &str) -> Result<()> {
    if let Some(why) = crate::deps::dependency_name_refusal(name) {
        bail!(
            "dependency name '{name}' is refused: {why}\n  {}",
            crate::deps::DEPENDENCY_NAME_RULE
        );
    }
    Ok(())
}

/// Refuse a name that would install inside the directory of one already in `tonpa.toml` or
/// `tonpa.lock`, or hold one inside its own (#1991), before anything is fetched, resolved or
/// written. The lock as well as the declarations: `add` writes a name only the lock holds
/// back beside the new one, and [`load_lock`] refuses a lock holding such a pair. A name that
/// differs from one of those only in letter case is the same directory (#1994), and refused too.
fn refuse_overlap(name: &str, config: &TonpaConfig, lock: &LockFile) -> Result<()> {
    use crate::deps::{dependency_names_differ_only_in_case, dependency_names_overlap};
    let declared = config
        .dependencies
        .keys()
        .map(|n| (n.as_str(), "tonpa.toml"));
    let locked = lock
        .packages
        .iter()
        .map(|p| (p.name.as_str(), "tonpa.lock"));
    if let Some((other, file)) = declared.chain(locked).find(|(other, _)| {
        dependency_names_differ_only_in_case(name, other) || dependency_names_overlap(name, other)
    }) {
        if dependency_names_differ_only_in_case(name, other) {
            bail!(
                "dependency name '{name}' is refused: it differs only in letter case from \
                 '{other}', already in {file}: on a disk that folds case they install in one \
                 directory"
            );
        }
        // By segment count: lowercasing can change a name's length in bytes.
        let (outer, inner) = if other.split('/').count() < name.split('/').count() {
            (other, name)
        } else {
            (name, other)
        };
        bail!(
            "dependency name '{name}' is refused: it overlaps '{other}', already in {file}: \
             '{inner}' would install inside the directory of '{outer}'"
        );
    }
    Ok(())
}

/// Parse a source string into a Dependency.
/// Accepts:
///   - Full URL: https://...
///   - GitHub shorthand: org/repo  or  org/repo@tag
fn parse_source(source: &str) -> Result<Dependency> {
    if source.starts_with("http://") || source.starts_with("https://") {
        return Ok(Dependency {
            url: Some(source.to_string()),
            ..Dependency::default()
        });
    }

    // Local paths BEFORE the GitHub shorthand, because every one of them contains a slash
    // and would otherwise be read as `org/repo`. `yidam tonpa add ../sibling` did not reach
    // the "not yet supported" error it was supposed to — it built
    // `https://github.com/../sibling/releases/latest/download/bundle.yiz` and asked the
    // network about it.
    //
    // `path@rev` pins it (#1466). Split on the last `@` and only when what follows has no
    // `/`, so a directory with an `@` in its name is still a path.
    if source.starts_with('.') || source.starts_with('/') || source.starts_with('~') {
        let (path, rev) = match source.rsplit_once('@') {
            Some((p, r)) if !r.is_empty() && !r.contains('/') && !p.is_empty() => {
                (p, Some(r.to_string()))
            }
            _ => (source, None),
        };
        return Ok(Dependency {
            path: Some(path.to_string()),
            rev,
            ..Dependency::default()
        });
    }

    if source.contains('/') && !source.contains("://") {
        let (repo, tag) = source
            .split_once('@')
            .map(|(r, t)| (r, Some(t.to_string())))
            .unwrap_or((source, None));
        return Ok(Dependency {
            github: Some(repo.to_string()),
            tag,
            ..Dependency::default()
        });
    }

    bail!(
        "cannot parse source '{source}'\n  expected a URL (https://...), GitHub shorthand (org/repo[@tag]), or a local path (./ ../ / ~)[@commit]"
    );
}

#[cfg(test)]
mod tests {
    use super::parse_source;

    #[test]
    fn a_path_with_a_rev_is_pinned_and_one_without_is_not() {
        let d = parse_source("../sibling@6ca345d").unwrap();
        assert_eq!(d.path.as_deref(), Some("../sibling"));
        assert_eq!(d.rev.as_deref(), Some("6ca345d"));
        assert!(!d.is_live_path());

        let d = parse_source("../sibling").unwrap();
        assert_eq!(
            (d.path.as_deref(), d.rev.as_deref()),
            (Some("../sibling"), None)
        );
        assert!(d.is_live_path());
    }

    /// An `@` inside a directory name is not a pin: what follows it contains a `/`.
    #[test]
    fn an_at_sign_in_a_directory_name_is_still_a_path() {
        let d = parse_source("../team@home/corpus").unwrap();
        assert_eq!(d.path.as_deref(), Some("../team@home/corpus"));
        assert_eq!(d.rev, None);
    }

    #[test]
    fn github_shorthand_is_unchanged() {
        let d = parse_source("org/repo@v1").unwrap();
        assert_eq!(d.github.as_deref(), Some("org/repo"));
        assert_eq!(d.tag.as_deref(), Some("v1"));
        assert_eq!(d.rev, None);
    }
}
