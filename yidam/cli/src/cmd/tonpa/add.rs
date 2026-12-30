use anyhow::{bail, Result};
use std::path::Path;

use super::config::{
    github_base, github_name, load_config, load_lock, name_from_url, refuse_unknown_keys,
    resolve_url, save_config, save_lock, Dependency, LockFile, TonpaConfig,
};
use super::install::{install_package, latest_tag, no_bundle_on, refuse_links};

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
    crate::paths::yidam_corpus_dir(&crate::worktree::sibling(&root_of(tonpa_dir), rel))
}

pub async fn cmd_add(
    source: &str,
    name_override: Option<&str>,
    export: Option<&str>,
    remote: Option<&str>,
    tonpa_dir: &Path,
    config_path: &Path,
    lock_path: &Path,
) -> Result<()> {
    let mut config = load_config(config_path)?;
    let mut lock = load_lock(lock_path)?;
    crate::deps::refuse_linked_config(config_path)?;

    let mut dep = parse_source(source)?;
    // An export is read at a commit, so only a pinned path has one (RFC-0063 §1).
    if let Some(export) = export {
        if dep.pinned_path().is_none() {
            bail!("{}", super::config::export_refusal(&dep, export));
        }
        dep.export = Some(export.to_string());
    }
    // A remote is where a pin is fetched from, so only a pinned path has one (#3088).
    if let Some(remote) = remote {
        if dep.pinned_path().is_none() {
            bail!("{}", super::pinned::remote_needs_a_pin(remote));
        }
        if let Some(why) = super::pinned::remote_refusal(remote) {
            bail!("{why}");
        }
        dep.remote = Some(remote.to_string());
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
            refuse_links(tonpa_dir, &name)?;
            refuse_unknown_keys(lock_path)?;
            // With a remote and no sibling, the commit is fetched, and `rev` has to be whole.
            let sibling = crate::worktree::sibling(&root_of(tonpa_dir), &rel);
            let token = super::install::token_for(&crate::env::Env::process(), &name);
            let objects = super::pinned::objects(
                &name,
                &sibling,
                dep.remote.as_deref(),
                &rev,
                tonpa_dir,
                token.as_ref(),
            )?;
            let sha = super::pinned::resolve(objects.path(), &rev)?;
            println!("Adding {name} at {sha}");
            let locked = super::pinned::materialize(
                &name,
                &rel,
                objects.path(),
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

    let name = match (name_override, &dep.github) {
        (Some(n), _) => n.to_string(),
        (None, Some(github)) => github_name(github),
        (None, None) => name_from_url(&resolve_url(&dep)?),
    };
    refuse_name(&name)?;

    if config.dependencies.contains_key(&name) {
        bail!("dependency '{name}' already declared — use `yidam tonpa update {name}` to refresh");
    }
    refuse_overlap(&name, &config, &lock)?;
    refuse_links(tonpa_dir, &name)?;
    refuse_unknown_keys(lock_path)?;

    // `org/repo` is the latest release, read as its tag and declared at it (#2327). The
    // `releases/latest` address serves other bytes after the producer's next release, so a lock
    // naming it could not be installed from again; the tagged address keeps serving these.
    let resolved_latest = match (&dep.github, &dep.tag) {
        (Some(github), None) => {
            let env = crate::env::Env::process();
            let token = super::install::token_for(&env, &name);
            let tag = latest_tag(&github_base(&env)?, github, token.as_ref()).await?;
            dep.tag = Some(tag.clone());
            Some((github.clone(), tag))
        }
        _ => None,
    };
    let url = resolve_url(&dep)?;

    match &resolved_latest {
        Some((_, tag)) => println!("Adding {name} at {tag}"),
        None => println!("Adding {name}"),
    }
    let locked = install_package(&name, &url, tonpa_dir, None)
        .await
        .map_err(|e| match &resolved_latest {
            Some((github, tag)) => no_bundle_on(e, github, tag),
            None => e,
        })?;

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
    let declared = config
        .dependencies
        .keys()
        .map(|n| (n.as_str(), "tonpa.toml"));
    let locked = lock
        .packages
        .iter()
        .map(|p| (p.name.as_str(), "tonpa.lock"));
    if let Some((file, (what, why))) = declared
        .chain(locked)
        .find_map(|(other, file)| sharing(name, other).map(|s| (file, s)))
    {
        bail!("dependency name '{name}' is refused: {what}, already in {file}: {why}");
    }
    Ok(())
}

/// Refuse a name `tonpa.toml` declares that shares a directory with one only `tonpa.lock`
/// holds (#1997), before `install` or `update` fetches, resolves or writes anything. Each
/// loader checks its own file, and neither command drops a lock entry nothing declares, so the
/// lock they saved held the pair and [`load_lock`] refused it from then on. Every declared
/// name is compared, a path dependency's too, as [`refuse_overlap`] compares them for `add`.
pub(super) fn refuse_lock_overlap(config: &TonpaConfig, lock: &LockFile) -> Result<()> {
    let lock_only = lock
        .packages
        .iter()
        .map(|p| p.name.as_str())
        .filter(|n| !config.dependencies.contains_key(*n));
    for old in lock_only {
        // Every declared name `old` clashes with: put back in place of only the first, it
        // would sit beside the rest, and `tonpa.toml` would no longer load.
        let clashing: Vec<&str> = config
            .dependencies
            .keys()
            .map(String::as_str)
            .filter(|name| sharing(name, old).is_some())
            .collect();
        let Some((name, (what, why))) = clashing
            .first()
            .and_then(|name| sharing(name, old).map(|s| (*name, s)))
        else {
            continue;
        };
        let names = quoted_list(&clashing);
        bail!(
            "dependency name '{name}' in tonpa.toml is refused: {what}, which only tonpa.lock \
             holds: {why}\n  to drop '{old}': put it back in tonpa.toml in place of {names}, \
             run `yidam tonpa remove {old}`, then declare {names} again and run `yidam tonpa \
             install`"
        );
    }
    Ok(())
}

/// `'a'`, `'a' and 'b'`, `'a', 'b' and 'c'`.
fn quoted_list(names: &[&str]) -> String {
    let quoted: Vec<String> = names.iter().map(|n| format!("'{n}'")).collect();
    match quoted.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => quoted.concat(),
    }
}

/// How `name` shares one directory under `.yidam/tonpa/` with `other`, as the refusals word
/// it: what `name` is to `other`, and what that does on disk. `None` when they install apart.
fn sharing(name: &str, other: &str) -> Option<(String, String)> {
    use crate::deps::{dependency_names_differ_only_in_case, dependency_names_overlap};
    if dependency_names_differ_only_in_case(name, other) {
        return Some((
            format!("it differs only in letter case from '{other}'"),
            "on a disk that folds case they install in one directory".to_string(),
        ));
    }
    if !dependency_names_overlap(name, other) {
        return None;
    }
    // By segment count: lowercasing can change a name's length in bytes.
    let (outer, inner) = if other.split('/').count() < name.split('/').count() {
        (other, name)
    } else {
        (name, other)
    };
    Some((
        format!("it overlaps '{other}'"),
        format!("'{inner}' would install inside the directory of '{outer}'"),
    ))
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
    use super::{parse_source, refuse_lock_overlap};
    use crate::cmd::tonpa::config::{LockFile, TonpaConfig};

    fn declared(names: &[&str]) -> TonpaConfig {
        let body: String = names
            .iter()
            .map(|n| format!("[dependencies.\"{n}\"]\nurl = \"u\"\n"))
            .collect();
        toml::from_str(&body).unwrap()
    }

    fn locked(names: &[&str]) -> LockFile {
        let body: String = names
            .iter()
            .map(|n| format!("[[package]]\nname = \"{n}\"\nurl = \"u\"\nsha256 = \"h\"\n"))
            .collect();
        toml::from_str(&body).unwrap()
    }

    fn refusal(declare: &[&str], lock: &[&str]) -> Option<String> {
        refuse_lock_overlap(&declared(declare), &locked(lock))
            .err()
            .map(|e| e.to_string())
    }

    /// A declared name inside one only the lock holds, and the reverse (#1997).
    #[test]
    fn a_declared_name_overlapping_one_only_the_lock_holds_is_refused() {
        assert_eq!(
            refusal(&["a/b"], &["a"]).as_deref(),
            Some(
                "dependency name 'a/b' in tonpa.toml is refused: it overlaps 'a', which only \
                 tonpa.lock holds: 'a/b' would install inside the directory of 'a'\n  to drop \
                 'a': put it back in tonpa.toml in place of 'a/b', run `yidam tonpa remove a`, \
                 then declare 'a/b' again and run `yidam tonpa install`"
            )
        );
        let reverse = refusal(&["a"], &["a/b"]).unwrap();
        assert!(
            reverse.starts_with(
                "dependency name 'a' in tonpa.toml is refused: it overlaps 'a/b', which only \
                 tonpa.lock holds: 'a/b' would install inside the directory of 'a'\n"
            ),
            "{reverse}"
        );
    }

    #[test]
    fn a_declared_name_differing_only_in_case_from_one_only_the_lock_holds_is_refused() {
        let message = refusal(&["Up"], &["up"]).unwrap();
        assert!(
            message.starts_with(
                "dependency name 'Up' in tonpa.toml is refused: it differs only in letter case \
                 from 'up', which only tonpa.lock holds: on a disk that folds case they install \
                 in one directory\n  to drop 'up':"
            ),
            "{message}"
        );
    }

    /// Every declared name the lock-only one clashes with is named in the way out, or putting
    /// it back in place of the first leaves it beside the rest, in a file that does not load.
    #[test]
    fn the_way_out_names_every_declared_name_that_clashes() {
        assert_eq!(
            refusal(&["a/b", "a/c", "z"], &["a"]).as_deref(),
            Some(
                "dependency name 'a/b' in tonpa.toml is refused: it overlaps 'a', which only \
                 tonpa.lock holds: 'a/b' would install inside the directory of 'a'\n  to drop \
                 'a': put it back in tonpa.toml in place of 'a/b' and 'a/c', run `yidam tonpa \
                 remove a`, then declare 'a/b' and 'a/c' again and run `yidam tonpa install`"
            )
        );
        let three = refusal(&["a/b", "a/c", "A/d"], &["a"]).unwrap();
        assert!(
            three.contains("in place of 'A/d', 'a/b' and 'a/c', run"),
            "{three}"
        );
    }

    /// A lock-only name apart from every declared one does not end the comparison, before or
    /// after the one that clashes.
    #[test]
    fn an_unrelated_lock_only_name_does_not_end_the_comparison() {
        let order: Vec<String> = locked(&["zz", "a"])
            .packages
            .into_iter()
            .map(|p| p.name)
            .collect();
        assert_eq!(order, ["zz", "a"]);
        let one = "dependency name 'a/b' in tonpa.toml is refused: it overlaps 'a', which only \
                   tonpa.lock holds: 'a/b' would install inside the directory of 'a'\n  to drop \
                   'a': put it back in tonpa.toml in place of 'a/b', run `yidam tonpa remove a`, \
                   then declare 'a/b' again and run `yidam tonpa install`";
        assert_eq!(refusal(&["a/b"], &["zz", "a"]).as_deref(), Some(one));
        assert_eq!(refusal(&["a/b"], &["a", "zz"]).as_deref(), Some(one));
    }

    /// A name both files hold is a declaration's own entry, not a stale one; a lock-only name
    /// apart from every declared one is left to `install` and `update` as it was.
    #[test]
    fn a_declared_lock_entry_or_an_unrelated_one_is_not_refused() {
        assert_eq!(refusal(&["a"], &["a"]), None);
        assert_eq!(refusal(&["new"], &["old"]), None);
        assert_eq!(refusal(&["a/b"], &["a/c", "ab"]), None);
        assert_eq!(refusal(&[], &["a"]), None);
        assert_eq!(refusal(&["a"], &[]), None);
    }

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
