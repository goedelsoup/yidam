//! Whether a command that publishes may run at all (#2541).
//!
//! `.yidam/private-paths` used to be read by a vault push and by a release, and by nothing
//! else that lets corpus text out. `yidam export --format web` wrote the declared directory
//! into a site and exited 0.
//!
//! # One rule, and it is the vault's
//!
//! [`clear`] asks `disclose/derived`, the decision `vault push` asks, and hands it what this
//! artifact is built from. The intersection test, what counts as a placeholder and a
//! repository's own override in `.yidam/policy/` are therefore the same here as there. Only
//! the list of sources is this module's, and each caller states its own.
//!
//! # Whole, or not at all
//!
//! Nothing here filters. Leaving nodes out would have to be shown not to leak through the
//! node index, the vector index's `text` column and git history. Two audiences are two
//! repositories joined by a dependency, which every refusal says.
//!
//! # What is not a publication
//!
//! A read by the person who holds the checkout: `query`, `pack`, `show`, `serve` over stdio or
//! on loopback. What a remote service is sent to answer (a hosted encoder, a source, a model)
//! is not an artifact either, and `directories.md` names those channels under what the file
//! does not cover.

use std::path::Path;

use anyhow::{bail, Context, Result};

use crate::vault::{derived_sources, Derived};

/// Where the two-repository answer is written down.
const TWO_REPOSITORIES: &str =
    "https://github.com/goedelsoup/yidam/blob/main/docs/sharing-derivations.md#two-audiences-are-two-repositories";

/// What a bundle carries: the vault's list for one, and the two directories
/// [`crate::cmd::bundle::render_bundle`] also packs that the list does not name.
pub(crate) fn bundle_sources() -> Vec<&'static str> {
    [
        derived_sources(Derived::Bundle),
        &[".yidam/roles", ".yidam/index"],
    ]
    .concat()
}

/// What a row of the vector index carries, and the index itself.
pub(crate) fn index_sources() -> Vec<&'static str> {
    [derived_sources(Derived::Index), &[".yidam/index"]].concat()
}

/// What a server answers from. A bundle's sources without the roles, which no tool serves, and
/// with the two directories a tool reads that no bundle carries.
#[cfg(feature = "serve-http")]
fn served_sources() -> Vec<&'static str> {
    [
        derived_sources(Derived::Bundle),
        &[".yidam/index", ".yidam/asks", ".yidam/sources"],
    ]
    .concat()
}

/// Refuse to go on if anything `root` declares private is part of `sources`.
///
/// `doing` completes "refusing to …" and `kind` names the artifact. Called before anything is
/// written, bound or sent. A repository that declares nothing does not reach the policy engine.
pub(crate) fn clear(root: &Path, doing: &str, kind: &str, sources: &[&str]) -> Result<()> {
    let private = declared(root).with_context(|| format!("refusing to {doing}"))?;
    if private.is_empty() {
        return Ok(());
    }
    let verdict = crate::policy::Policies::load(root)?.decide(
        "disclose/derived",
        &crate::policy::input::built_from(root, kind, sources, &private),
    )?;
    if verdict.allow {
        return Ok(());
    }
    let why: Vec<String> = verdict
        .deny
        .iter()
        .map(|d| format!("  {}\n", d.msg))
        .collect();
    bail!(
        "refusing to {doing}: `.yidam/private-paths` covers part of it.\n{}  \
         Nothing was written or sent. The whole artifact is refused, because no command leaves \
         the private part out.\n  \
         For two audiences, keep two repositories and join them with a dependency:\n  \
         {TWO_REPOSITORIES}",
        why.concat()
    );
}

/// [`clear`] for a git bundle, which carries every tracked file and not only `.yidam/`.
///
/// Judged by the commit checked out at `root`. A declared path that only history holds is not
/// seen, as it is not by the rule for material at rest.
pub(crate) fn clear_repository(root: &Path) -> Result<()> {
    const DOING: &str = "put a git bundle of this repository in the vault";
    if declared(root)
        .with_context(|| format!("refusing to {DOING}"))?
        .is_empty()
    {
        return Ok(());
    }
    let tracked = crate::git::Git::new(root)
        .args(["ls-tree", "-z", "--name-only", "HEAD"])
        .run()?;
    let tops: Vec<&str> = tracked.split('\0').filter(|t| !t.is_empty()).collect();
    clear(root, DOING, "git bundle", &tops)
}

/// [`clear`] for a server another machine can reach, over the corpus at `root` and every
/// dependency it reads from a checkout on this machine.
///
/// A dependency declared by `path` is a corpus with a declaration of its own, and its nodes are
/// served beside these. One fetched as a bundle carries no declaration, and neither does a
/// `.yiz` named by `--bundle`: the command that would have made it refused instead.
#[cfg(feature = "serve-http")]
pub(crate) fn clear_server(root: &Path, how: &str) -> Result<()> {
    clear(
        root,
        &format!("serve this corpus with {how}"),
        "served corpus",
        &served_sources(),
    )?;
    let config = crate::deps::load_config(&crate::paths::tonpa_config_path(root))?;
    for (name, dep) in &config.dependencies {
        let Some(path) = &dep.path else { continue };
        clear(
            &root.join(path),
            &format!("serve this corpus with {how}, because of its dependency `{name}` at {path}"),
            "served dependency",
            &[".yidam/corpus"],
        )?;
    }
    Ok(())
}

/// The declared paths, read so that a line this cannot apply is a refusal.
///
/// [`crate::vault::read_private_paths`] owns the format. It returns a line as it was written,
/// and a line the intersection test cannot match, such as `../x` or `a/*`, would then read as
/// "not in the way". A person who wrote it meant to protect something.
fn declared(root: &Path) -> Result<Vec<String>> {
    let file = root.join(".yidam").join("private-paths");
    match std::fs::symlink_metadata(&file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(e).with_context(|| format!("reading {}", file.display()));
        }
        // A link to nothing is a declaration nobody can read, and not an absent one.
        Ok(_) => std::fs::metadata(&file).with_context(|| format!("reading {}", file.display()))?,
    };
    crate::vault::read_private_paths(root)?
        .into_iter()
        .map(|line| {
            applicable(root, &line).with_context(|| {
                format!(
                    "`{line}` in .yidam/private-paths is not a path this can apply. Write one \
                     file or directory per line, relative to the repository root, with any \
                     comment on a line of its own"
                )
            })
        })
        .collect()
}

/// `line` as the plain relative path the policy compares, or `None` where it is not one.
fn applicable(root: &Path, line: &str) -> Option<String> {
    if line.starts_with('/')
        || line
            .chars()
            .any(|c| c == '\\' || c.is_control() || c == '\u{feff}')
    {
        return None;
    }
    let parts: Vec<&str> = line
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if parts.is_empty() || parts.contains(&"..") {
        return None;
    }
    let path = parts.join("/");
    // A name may hold any of these, so one that is there is taken at its word.
    let pattern = path.contains(['*', '?', '[']) || path.contains(" #");
    (!pattern || root.join(&path).exists()).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    const SECRET: &str = ".yidam/corpus/secret";

    fn corpus(declaration: &str) -> tempfile::TempDir {
        let tmp = tempfile::TempDir::new().unwrap();
        fs::create_dir_all(tmp.path().join(SECRET)).unwrap();
        fs::write(tmp.path().join(SECRET).join("x.yml"), "label: X\n").unwrap();
        fs::write(tmp.path().join(".yidam/private-paths"), declaration).unwrap();
        tmp
    }

    fn cleared(root: &Path) -> Result<()> {
        clear(root, "write the thing", "thing", &[".yidam/corpus"])
    }

    /// The spellings that name the directory all refuse by the vault's rule.
    #[test]
    fn a_declared_path_refuses_however_it_is_spelled() {
        for line in [
            SECRET.to_string(),
            format!("{SECRET}/"),
            format!("./{SECRET}"),
            ".yidam//corpus/./secret".to_string(),
            ".yidam".to_string(),
        ] {
            let tmp = corpus(&format!("# why\n\n{line}\n"));
            let e = format!("{:#}", cleared(tmp.path()).unwrap_err());
            assert!(e.contains("refusing to write the thing"), "{line}: {e}");
            assert!(e.contains("is declared private"), "{line}: {e}");
            assert!(e.contains(TWO_REPOSITORIES), "{line}: {e}");
        }
    }

    /// A line the intersection test could only miss is a refusal that quotes it.
    #[test]
    fn a_line_that_cannot_be_applied_refuses() {
        for line in [
            "/",
            ".",
            "/abs/path",
            "../sibling",
            ".yidam/corpus/../corpus/secret",
            ".yidam/corpus/secret/*",
            ".yidam/corpus/secret # embargoed",
            ".yidam\\corpus\\secret",
            "C:/corpus/secret",
            "\u{feff}.yidam/corpus/secret",
        ] {
            let tmp = corpus(&format!("{line}\n"));
            let e = format!("{:#}", cleared(tmp.path()).unwrap_err());
            assert!(
                e.contains("is not a path this can apply"),
                "{line:?} was not refused as malformed: {e}"
            );
        }
    }

    /// The declaration is unreadable four ways, and none of them is "nothing declared".
    #[test]
    fn a_declaration_that_cannot_be_read_refuses() {
        let tmp = corpus("");
        let file = tmp.path().join(".yidam/private-paths");
        fs::write(&file, [0xff, 0xfe, 0x00]).unwrap();
        assert!(cleared(tmp.path()).is_err(), "not UTF-8");
        fs::remove_file(&file).unwrap();
        fs::create_dir(&file).unwrap();
        assert!(cleared(tmp.path()).is_err(), "a directory");
        fs::remove_dir(&file).unwrap();
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("nowhere", &file).unwrap();
            assert!(cleared(tmp.path()).is_err(), "a link to nothing");
            fs::remove_file(&file).unwrap();
        }
        assert!(cleared(tmp.path()).is_ok(), "and absent is absent");
    }

    #[test]
    fn what_is_not_in_the_way_does_not_refuse() {
        for line in [
            "",
            "# only a comment\n",
            ".yidam/corpus/secre",
            ".yidam/corpus/not-there",
            "dossier",
        ] {
            let tmp = corpus(line);
            fs::create_dir(tmp.path().join("dossier")).unwrap();
            fs::write(tmp.path().join("dossier/notes.txt"), "x").unwrap();
            assert!(cleared(tmp.path()).is_ok(), "{line:?}");
        }
        // Declared before there is anything in it, which the vault's rule lets pass.
        let tmp = corpus(".yidam/corpus/later\n");
        fs::create_dir(tmp.path().join(".yidam/corpus/later")).unwrap();
        fs::write(tmp.path().join(".yidam/corpus/later/README.md"), "x").unwrap();
        assert!(cleared(tmp.path()).is_ok());
    }

    /// The repository's own rule answers here as it does for a vault push.
    #[test]
    fn a_local_policy_decides_here_too() {
        let tmp = corpus(&format!("{SECRET}\n"));
        let at = tmp.path().join(".yidam/policy/disclose");
        fs::create_dir_all(&at).unwrap();
        fs::write(
            at.join("derived.rego"),
            "package yidam.disclose.derived\n\ndecision := {\"allow\": true, \"deny\": set()}\n",
        )
        .unwrap();
        cleared(tmp.path()).unwrap();
    }
}
