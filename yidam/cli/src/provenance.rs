//! Recording which yidam a derived repository came from.
//!
//! [VERSIONING.md](../../../VERSIONING.md) specifies that "every derived repo carries a
//! `.yidam.toml` at its root" pinning the yidam it came from. Nothing
//! wrote it, so no derived repo had one, and a repo with no recorded origin cannot be
//! upgraded — there is no baseline to compute a forward change against.
//!
//! This module writes that file at the only moment the information is available: while the
//! yidam source tree is still a git repository. `clone` and `overlay` both copy the template
//! *without* its `.git`, so by the time the bootstrap agent runs there is nothing left to
//! read the origin from.
//!
//! `commit` is the field that makes the pin resolvable, and `release` is the one version it
//! records. A pin written before `cli/v0.37.0` also has `template`, the nearest tag of a `v*`
//! series that ended at `v0.26.0` (#2593). Nothing here writes it or reads it, and a pin that
//! still has one loads as before.

use anyhow::{bail, Context, Result};
use std::path::Path;

/// Where a derived repository's provenance is recorded, relative to its root.
pub const MANIFEST: &str = ".yidam.toml";

/// The tag pattern that names a **release**: `cli/v<semver>`, the tag the release workflow
/// publishes binaries for and the re-vendor task pins (#1308).
///
/// Three dotted numbers in the glob itself, not only in the check after it: `describe`
/// answers with the *nearest* match, so a malformed tag such as `cli/v0.26` that the glob
/// let through would stand in front of the real release behind it and read `unreleased`.
pub const RELEASE_TAG_GLOB: &str = "cli/v[0-9]*.[0-9]*.[0-9]*";

/// Release tags `release` never names: a pre-release such as `cli/v0.27.0-rc.1`, which the
/// `template` clock could not place in the version order (RFC-0065 §1), and a fourth number.
pub const RELEASE_TAG_EXCLUDE: &[&str] = &["cli/v*-*", "cli/v*.*.*.*"];

/// What `release` reads when no release tag is in the pin's history.
pub const UNRELEASED: &str = "unreleased";

/// The version a release tag names, when the tag is `cli/vX.Y.Z` and nothing more.
///
/// The same shape `newest_release` in the task layer counts, so the field and the clock
/// that reads it agree on what a release is.
pub fn release_version(tag: &str) -> Option<(u64, u64, u64)> {
    let rest = tag.strip_prefix("cli/v")?;
    let mut parts = rest.split('.');
    let mut next = || -> Option<u64> {
        let p = parts.next()?;
        if p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        p.parse().ok()
    };
    let v = (next()?, next()?, next()?);
    parts.next().is_none().then_some(v)
}

/// The release a `release` field counts from: `cli/v0.23.0+5` counts from `cli/v0.23.0`.
pub fn base_release(field: &str) -> &str {
    field.split_once('+').map_or(field, |(base, _)| base)
}

/// The newest `cli/vX.Y.Z` tag the repository at `root` holds, on any branch.
///
/// What `yidam clone` copies when it is not told otherwise. The tags this checkout has, and not
/// the ones its origin has: a clone fetches them all, and the command works with no network.
pub fn newest_release(root: &Path) -> Option<String> {
    git_output(
        root,
        &["for-each-ref", "--format=%(refname)", "refs/tags/cli/"],
    )?
    .lines()
    .filter_map(|r| r.strip_prefix("refs/tags/"))
    .filter_map(|tag| Some((release_version(tag)?, tag)))
    .max()
    .map(|(_, tag)| tag.to_string())
}

/// Where the checkout at `root` came from, followed past any checkout on this machine.
///
/// A yidam cloned from another directory has that directory as its origin. Written into a pin it
/// names a place no other machine has, and no release can be downloaded from it. That checkout
/// knows where it came from in turn, so it is asked. One that has no origin is the answer.
fn origin(root: &Path) -> Option<String> {
    /// A pair of checkouts can name each other.
    const HOPS: usize = 8;
    let of = |at: &Path| git_output(at, &["remote", "get-url", "origin"]);
    let mut at = root.to_path_buf();
    let mut url = of(&at)?;
    for _ in 0..HOPS {
        let dir = at.join(url.strip_prefix("file://").unwrap_or(&url));
        if !dir.is_dir() {
            break;
        }
        let Some(next) = of(&dir) else { break };
        (at, url) = (dir, next);
    }
    Some(url)
}

/// The nearest tag matching `glob` at or before HEAD, and how many commits HEAD is past it.
///
/// Asked with `--long`, whose answer is always `<tag>-<n>-g<sha>`. The tag itself may hold
/// a `-`, so the two trailing fields are split off from the right.
fn describe_nearest(root: &Path, glob: &str, exclude: &[&str]) -> Option<(String, u64)> {
    let mut args = vec!["describe", "--tags", "--long", "--match", glob];
    for ex in exclude {
        args.extend(["--exclude", ex]);
    }
    args.push("HEAD");
    let out = git_output(root, &args)?;
    let mut fields = out.rsplitn(3, '-');
    let _sha = fields.next()?;
    let n = fields.next()?.parse().ok()?;
    let tag = fields.next()?;
    Some((tag.to_string(), n))
}

/// `<tag>` when exact, `<tag>+<n>` when `n` commits past (RFC-0065 §2). Git's own
/// `<tag>-<n>-g<sha>` repeats the commit already in `commit`, and `-<n>` reads as a semver
/// pre-release.
fn nearest(tag: &str, n: u64) -> String {
    if n == 0 {
        tag.to_string()
    } else {
        format!("{tag}+{n}")
    }
}

/// What a `.yidam.toml` records, as TOML reads it (#2711).
///
/// The reader for every command but `due`, whose `template.rs` still has its own.
///
/// Each field is as written, trimmed, and `None` where the key is absent or not a string. A
/// `commit` of `unknown` is what [`Provenance`] writes for a tree with no git, so it is kept:
/// whether it is usable is the caller's question. A key this does not name is ignored.
///
/// The mise tasks read the same file with `sed`, because `yidam-build` runs where no binary is
/// installed yet. `tests/suite/vendor_status.rs` holds the two to one table of spellings.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pin {
    pub origin: Option<String>,
    pub commit: Option<String>,
    pub committed: Option<String>,
    /// `None` on a pin written before RFC-0065, which had no such field.
    pub release: Option<String>,
    /// `[build] features`: what this repository's binary must have beyond the released set.
    pub features: Vec<String>,
}

impl Pin {
    /// Read the text of a `.yidam.toml`. `Err` where it is not TOML.
    pub fn parse(text: &str) -> Result<Self, toml::de::Error> {
        let file: toml::Table = toml::from_str(text)?;
        let field = |key: &str| {
            let value = file.get("yidam")?.get(key)?.as_str()?;
            Some(value.trim().to_string())
        };
        let features = file.get("build").and_then(|b| b.get("features"));
        Ok(Self {
            origin: field("origin"),
            commit: field("commit"),
            committed: field("committed"),
            release: field("release"),
            features: features
                .and_then(toml::Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|f| f.as_str().map(str::to_string))
                .collect(),
        })
    }

    /// The pin of the repository at `root`, or `None` where there is no file or it is not TOML.
    pub fn at(root: &Path) -> Option<Self> {
        Self::parse(&std::fs::read_to_string(root.join(MANIFEST)).ok()?).ok()
    }
}

/// Git facts about the yidam tree a derived repo is being created from.
#[derive(Debug, PartialEq, Eq)]
pub struct Provenance {
    pub origin: String,
    pub commit: String,
    /// Author date of the pinned commit — not the date this repo ran the vendor step.
    /// It answers "how old is the prelude I am running", which staleness actually turns on.
    pub committed: String,
    /// The nearest `cli/vX.Y.Z` release at or before `commit`: the version this pin
    /// installs. `cli/v0.23.0+5` is five commits past it; `unreleased` is no release at all.
    ///
    /// `cli` cannot answer this. It names the binary that wrote the file, which is often
    /// not the one the pin installs.
    pub release: String,
    /// The `yidam` binary that wrote this manifest, as `<version> (<build commit>)`.
    ///
    /// The other four fields describe the template tree, and the tree is not what copies
    /// itself. A derived repository once carried a `.claude/worktrees/` copy of the template
    /// that the pinned commit had already learned to leave behind; an older binary earlier on
    /// PATH had done the copy, and nothing recorded that it had (#1076).
    pub cli: String,
}

/// This binary, in the form `cli` records.
///
/// Version and commit only. The feature list `--version` also prints says what the binary
/// can do next, not what it did here, and would make the field differ between two builds
/// of one commit that copied identically.
pub fn cli() -> String {
    let b = crate::report::YidamBlock::current();
    format!("{} ({})", b.version, b.commit)
}

fn git_output(root: &Path, args: &[&str]) -> Option<String> {
    crate::git::Git::new(root)
        .args(args)
        .try_run()
        .filter(|s| !s.is_empty())
}

impl Provenance {
    /// Read provenance from the yidam source tree at `root`.
    ///
    /// Every field degrades to `"unknown"` rather than failing: a template copied by hand,
    /// or extracted from a tarball, still produces a well-formed manifest. An honest
    /// `"unknown"` is upgradable-by-hand; a missing file is not upgradable at all.
    pub fn read(root: &Path) -> Self {
        Self {
            origin: origin(root).unwrap_or_else(|| "unknown".to_string()),
            commit: git_output(root, &["rev-parse", "HEAD"])
                .unwrap_or_else(|| "unknown".to_string()),
            committed: git_output(root, &["log", "-1", "--format=%as", "HEAD"])
                .unwrap_or_else(|| "unknown".to_string()),
            // `--match` because several layers release from one repository and routinely tag
            // the same commit. Without it this asks "any tag here?" and answers with
            // whichever git prefers: at `a7aaa5f`, which carries `cli/v0.4.0`,
            // `sdk/rust/v0.3.0` and `editor/v0.1.0`, it answers `editor/v0.1.0`.
            release: describe_nearest(root, RELEASE_TAG_GLOB, RELEASE_TAG_EXCLUDE)
                .filter(|(tag, _)| release_version(tag).is_some())
                .map_or_else(|| UNRELEASED.to_string(), |(tag, n)| nearest(&tag, n)),
            cli: cli(),
        }
    }

    pub fn render(&self) -> String {
        format!(
            "# Provenance of the yidam template this repository was derived from.\n\
             #\n\
             # Written at clone/overlay time, when the yidam source was still a git\n\
             # repository. Updated by `mise run yidam-vendor-update`.\n\
             #\n\
             # `commit` is the resolvable pin: it is what the re-vendor procedure and CI\n\
             # check out. `committed` is that commit's date. `release` is the cli/v*\n\
             # release the pin installs, `+n` when n commits past it, or \"unreleased\".\n\
             # `cli` is the binary that wrote this file, not the one the pin installs:\n\
             # version (build commit).\n\
             #\n\
             # See .yidam/.vendor/prelude/guidelines/directories.md for the re-vendor procedure.\n\
             \n\
             [yidam]\n\
             origin    = \"{}\"\n\
             commit    = \"{}\"\n\
             committed = \"{}\"\n\
             release   = \"{}\"\n\
             cli       = \"{}\"\n",
            self.origin, self.commit, self.committed, self.release, self.cli
        )
    }

    /// Whether `text` is a file [`Self::render`] wrote and nobody has touched since.
    fn wrote(text: &str) -> bool {
        let Ok(file) = toml::from_str::<toml::Table>(text) else {
            return false;
        };
        let field = |key: &str| Some(file.get("yidam")?.get(key)?.as_str()?.to_string());
        let read = || {
            Some(Self {
                origin: field("origin")?,
                commit: field("commit")?,
                committed: field("committed")?,
                release: field("release")?,
                cli: field("cli")?,
            })
        };
        read().is_some_and(|p| p.render() == text)
    }

    /// Refuse a `.yidam.toml` at `target` that [`Self::write`] would lose something from (#3131).
    ///
    /// `write` replaces the file, so it may only replace its own. Over one of those, a new pin
    /// changes the pin's values and nothing else, which is what `yidam-vendor-update` does to it.
    /// Anything else in the file is a person's: a `[build]` table, a comment, another spelling.
    /// Ask this before a command changes anything; `write` asks it again.
    pub fn require_replaceable(target: &Path) -> Result<()> {
        let path = target.join(MANIFEST);
        match std::fs::symlink_metadata(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            _ => {}
        }
        if std::fs::read_to_string(&path).is_ok_and(|text| Self::wrote(&text)) {
            return Ok(());
        }
        bail!(
            "{MANIFEST} already exists in {}, and is not as yidam writes it\n  \
             A new pin replaces the whole file, so anything added to it would be lost. It was \
             left as it is.\n  \
             If this repository is already overlaid, start at its BOOTSTRAP.md. To overlay it \
             again, move {MANIFEST} aside, run this again, and add what is yours to the new file.",
            target.display()
        )
    }

    /// Write `.yidam.toml` into a derived repository root. Refuses to replace a file that holds
    /// more than a pin.
    pub fn write(&self, target: &Path) -> Result<()> {
        Self::require_replaceable(target)?;
        let path = target.join(MANIFEST);
        std::fs::write(&path, self.render())
            .with_context(|| format!("writing {}", path.display()))?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::git::fixture::git;

    fn repo_with_commit(root: &Path) {
        crate::git::fixture::write(root, "a", "a");
        crate::git::fixture::repo(root, "seed");
    }

    #[test]
    fn reads_the_commit_and_its_date() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        repo_with_commit(root);

        let p = Provenance::read(root);
        assert_eq!(p.commit.len(), 40, "commit should be a full sha: {p:?}");
        assert_ne!(p.committed, "unknown");
    }

    #[test]
    fn release_names_the_cli_tag_and_counts_commits_past_it() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        repo_with_commit(root);
        assert_eq!(Provenance::read(root).release, UNRELEASED);

        // Every layer tags this commit; only the cli layer's tag names the release.
        for t in ["v0.1.0", "editor/v0.9.0", "sdk/rust/v0.5.0", "cli/v0.23.0"] {
            git(root, &["tag", t]);
        }
        assert_eq!(Provenance::read(root).release, "cli/v0.23.0");

        std::fs::write(root.join("b"), "b").unwrap();
        git(root, &["add", "."]);
        git(root, &["commit", "-q", "-m", "later"]);
        // A pre-release is never named, and the release behind it still is. Nor is a tag
        // of the wrong shape, which would otherwise stand nearest and hide it.
        for t in ["cli/v0.24.0-rc.1", "cli/v0.24", "cli/v0.24.0.1"] {
            git(root, &["tag", t]);
        }
        let p = Provenance::read(root);
        assert_eq!(p.release, "cli/v0.23.0+1");
    }

    #[test]
    fn a_release_tag_is_cli_v_and_three_numbers() {
        assert_eq!(release_version("cli/v0.23.0"), Some((0, 23, 0)));
        assert_eq!(release_version("cli/v10.2.33"), Some((10, 2, 33)));
        for bad in [
            "v0.23.0",
            "cli/v0.23",
            "cli/v0.23.0.1",
            "cli/v0.23.0-rc.1",
            "cli/v0.x.0",
            "cli/v.1.2",
            "cli/v0.23.0+5",
        ] {
            assert_eq!(release_version(bad), None, "{bad}");
        }
        assert_eq!(base_release("cli/v0.23.0+5"), "cli/v0.23.0");
        assert_eq!(base_release("cli/v0.23.0"), "cli/v0.23.0");
    }

    /// The pin that compiled a released commit: yidam cloned from a directory, whose own origin
    /// is where the releases are.
    #[test]
    fn an_origin_on_this_machine_is_followed_to_where_it_came_from() {
        let tmp = tempfile::TempDir::new().unwrap();
        let (first, second) = (tmp.path().join("first"), tmp.path().join("second"));
        for dir in [&first, &second] {
            std::fs::create_dir_all(dir).unwrap();
            repo_with_commit(dir);
        }
        let local = first.to_str().unwrap();
        git(&second, &["remote", "add", "origin", local]);
        assert_eq!(
            Provenance::read(&second).origin,
            local,
            "a checkout with no origin of its own is all there is to name"
        );

        let web = "https://github.com/goedelsoup/yidam.git";
        git(&first, &["remote", "add", "origin", web]);
        assert_eq!(Provenance::read(&first).origin, web);
        assert_eq!(Provenance::read(&second).origin, web);
        let url = format!("file://{local}");
        git(&second, &["remote", "set-url", "origin", &url]);
        assert_eq!(Provenance::read(&second).origin, web);

        // Two that name each other end rather than turning forever.
        let back = second.to_str().unwrap();
        git(&first, &["remote", "set-url", "origin", back]);
        Provenance::read(&second);
    }

    #[test]
    fn degrades_to_unknown_outside_a_git_repo() {
        let tmp = tempfile::TempDir::new().unwrap();
        let p = Provenance::read(tmp.path());
        assert_eq!(p.commit, "unknown");
        assert_eq!(p.release, UNRELEASED);
    }

    #[test]
    fn writes_a_parseable_manifest() {
        let tmp = tempfile::TempDir::new().unwrap();
        let src = tmp.path().join("src");
        let dst = tmp.path().join("dst");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::create_dir_all(&dst).unwrap();
        repo_with_commit(&src);

        let p = Provenance::read(&src);
        p.write(&dst).unwrap();

        let text = std::fs::read_to_string(dst.join(MANIFEST)).unwrap();
        let parsed: toml::Value = toml::from_str(&text).expect("manifest must be valid TOML");
        assert_eq!(
            parsed["yidam"]["commit"].as_str().unwrap(),
            p.commit,
            "commit must round-trip — it is the field the re-vendor resolves"
        );
        assert_eq!(parsed["yidam"]["release"].as_str().unwrap(), p.release);
        assert!(
            parsed["yidam"].get("template").is_none(),
            "the `v*` series ended at v0.26.0, so a new pin names no template version: {text}"
        );
        assert_eq!(
            parsed["yidam"]["cli"].as_str().unwrap(),
            format!(
                "{} ({})",
                env!("CARGO_PKG_VERSION"),
                env!("YIDAM_BUILD_COMMIT")
            ),
            "cli must name this binary — it is what attributes a bad copy to the tool that made it"
        );
    }
}
