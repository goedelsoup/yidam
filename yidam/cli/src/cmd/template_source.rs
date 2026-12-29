//! Which commit of the template `yidam clone` and `yidam overlay` copy.
//!
//! The newest release, unless `--ref` names another commit. Both commands used to copy the
//! commit the checkout was on. The documented way in is a fresh `git clone` of yidam, so that
//! was `main`, which is usually not released. No binary exists for such a pin, and the new
//! repository compiled the CLI on every machine that opened it (#1323). `yidam-vendor-update`
//! made the same choice for a repository that already exists (#1308).
//!
//! The commit is checked out beside the person's own checkout, which stays as it is. What is
//! copied is then what the pin names: an uncommitted edit in the checkout no longer travels
//! under a commit that does not hold it.

use anyhow::{bail, Context, Result};
use std::path::Path;

use crate::git::Git;
use crate::provenance::{newest_release, release_version, Provenance};
use crate::staged::Scratch;

use super::tracked;

/// The template at one commit, checked out until this is dropped.
pub(super) struct TemplateSource {
    checkout: Scratch,
    /// What to copy, relative to [`TemplateSource::root`].
    pub tracked: Vec<String>,
    /// The pin to write.
    pub provenance: Provenance,
}

impl TemplateSource {
    /// The template in the checkout at `root`: at `git_ref`, or at the newest release.
    ///
    /// Says which commit it took. The caller has already asked that `root` is a template.
    pub(super) fn open(root: &Path, git_ref: Option<&str>) -> Result<Self> {
        // First, so a source git cannot describe is refused in the words written for it.
        let here = tracked::paths(root)?;

        let release = match git_ref {
            Some(_) => None,
            None => newest_release(root),
        };
        // In full, so that a branch of the same name is not what is read.
        let full = release.as_ref().map(|tag| format!("refs/tags/{tag}"));
        let rev = full.as_deref().or(git_ref).unwrap_or("HEAD");
        let Some(commit) = commit_of(root, rev) else {
            bail!(
                "`{rev}` names no commit in {}\n  \
                 `--ref` takes a tag, branch or commit that this checkout holds. \
                 `git fetch --tags` there gets the newer ones.",
                root.display()
            );
        };

        let checkout = Scratch::checkout(root, &commit)
            .with_context(|| format!("checking out the template at `{rev}`"))?;
        let missing = crate::paths::missing_template_markers(checkout.path());
        if !missing.is_empty() {
            bail!(
                "the template at `{rev}` has no `{}/`\n  \
                 That commit cannot be bootstrapped from. Name another with `--ref`.",
                missing.join("/` or `")
            );
        }

        let provenance = Provenance::read(checkout.path());
        announce(root, git_ref, release.as_deref(), &provenance);

        let mut tracked = tracked::paths(checkout.path())?;
        let seeds = own_seeds(&here);
        tracked::copy_into(root, checkout.path(), &seeds, &[])?;
        tracked.extend(seeds);
        tracked.sort_unstable();
        tracked.dedup();

        Ok(Self {
            checkout,
            tracked,
            provenance,
        })
    }

    /// The directory the template is checked out in.
    pub(super) fn root(&self) -> &Path {
        self.checkout.path()
    }
}

fn commit_of(root: &Path, rev: &str) -> Option<String> {
    Git::new(root)
        .args(["rev-parse", "--verify", "--quiet"])
        .rev(format!("{rev}^{{commit}}"))
        .try_run()
        .filter(|sha| !sha.is_empty())
}

/// Say which commit was taken, and what to do for the other one.
fn announce(root: &Path, git_ref: Option<&str>, release: Option<&str>, taken: &Provenance) {
    let short = |sha: &str| sha[..sha.len().min(8)].to_string();
    if let Some(tag) = release {
        println!("Template: {tag}, the newest release in this checkout");
        match commit_of(root, "HEAD") {
            Some(head) if head != taken.commit => println!(
                "  This checkout is on {}. To copy that commit, pass `--ref HEAD`.",
                short(&head)
            ),
            _ => {}
        }
        return;
    }
    println!(
        "Template: {} ({})",
        git_ref.unwrap_or("HEAD"),
        short(&taken.commit)
    );
    if release_version(&taken.release).is_none() {
        println!("  This is not a release, so `mise run yidam-build` compiles the CLI.");
    }
    if git_ref.is_none() {
        println!("  This checkout has no `cli/v*` tag. `git fetch --tags` gets the releases.");
    }
}

/// The seed files a person committed to their checkout, and the files beside them.
///
/// Seeds are theirs and not the template's: no release holds one. So they come from the
/// checkout whichever commit the template comes from. The READMEs and `examples/` are the
/// template's, and come with it.
fn own_seeds(tracked: &[String]) -> Vec<String> {
    let under = tracked::under(tracked, "samudaya");
    if count_seeds(&under) == 0 {
        return Vec::new();
    }
    under
        .into_iter()
        .filter(|p| !p.starts_with("samudaya/examples/") && !p.ends_with("/README.md"))
        .collect()
}

/// Seed files the bootstrap will read, counted over the tracked set.
///
/// `samudaya/examples/` is excluded and nothing else is, which is the whole of why the domain
/// seed sets live there — `samudaya/examples/README.md` argues it at length, and
/// `yidam samudaya-audit` skips exactly the same one subdirectory. A set placed anywhere else
/// under `samudaya/` would be read as a **live seed of this repository** and copied into every
/// repository `overlay` is run against.
///
/// The count is over `paths`, so an uncommitted seed file does not raise it. That is the same
/// answer the copy gives: a file git does not track is not going to be copied either, and a
/// count that disagreed with the copy would announce a seed over a directory that arrived
/// empty.
pub(super) fn count_seeds(paths: &[String]) -> usize {
    paths
        .iter()
        .filter(|p| !p.starts_with("samudaya/examples/"))
        .filter(|p| !p.ends_with("/README.md"))
        .filter(|p| {
            let name = p.rsplit('/').next().unwrap_or(p);
            matches!(
                name.rsplit_once('.').map(|(_, ext)| ext).unwrap_or(""),
                "md" | "toml" | "yml"
            )
        })
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::git::fixture::{commit, git, init, write};
    use std::path::PathBuf;

    /// A template released as `cli/v0.9.0` and then `cli/v0.10.0`, with one commit after.
    /// `sadhana/README.md` says which of the three a copy came from.
    fn released(tmp: &Path) -> PathBuf {
        let root = tmp.join("yidam");
        std::fs::create_dir_all(&root).unwrap();
        init(&root);
        write(&root, "yidam/prelude/GRAPH.md", "the graph");
        write(&root, "samudaya/README.md", "how seeds work");
        for (says, tag) in [
            ("0.9.0", Some("cli/v0.9.0")),
            ("0.10.0", Some("cli/v0.10.0")),
            ("main", None),
        ] {
            write(&root, "sadhana/README.md", says);
            commit(&root, says);
            if let Some(tag) = tag {
                git(&root, &["tag", tag]);
            }
        }
        root
    }

    fn says(t: &TemplateSource) -> String {
        std::fs::read_to_string(t.root().join("sadhana/README.md")).unwrap()
    }

    /// The case that compiled: a checkout of `main`, past its newest release. `0.10.0` is
    /// newer than `0.9.0`, which an order of the names would get backwards.
    #[test]
    fn the_newest_release_is_taken_and_not_the_commit_the_checkout_is_on() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = released(tmp.path());

        let t = TemplateSource::open(&root, None).unwrap();
        assert_eq!(says(&t), "0.10.0");
        assert_eq!(t.provenance.release, "cli/v0.10.0");
        assert_eq!(
            Some(t.provenance.commit.clone()),
            commit_of(&root, "cli/v0.10.0")
        );
        assert_eq!(
            std::fs::read_to_string(root.join("sadhana/README.md")).unwrap(),
            "main",
            "the person's own checkout moved"
        );
    }

    /// A pre-release and another layer's tag are not releases of the CLI, and a tag on another
    /// branch is one.
    #[test]
    fn only_a_final_cli_tag_is_a_release_and_it_may_be_on_another_branch() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = released(tmp.path());
        for tag in ["cli/v0.11.0-rc.1", "editor/v9.0.0", "v9.0.0"] {
            git(&root, &["tag", tag]);
        }
        assert_eq!(newest_release(&root).as_deref(), Some("cli/v0.10.0"));

        git(&root, &["checkout", "-q", "--detach", "cli/v0.9.0"]);
        let t = TemplateSource::open(&root, None).unwrap();
        assert_eq!(says(&t), "0.10.0");
    }

    #[test]
    fn a_ref_is_taken_as_named() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = released(tmp.path());

        let head = TemplateSource::open(&root, Some("HEAD")).unwrap();
        assert_eq!(says(&head), "main");
        assert_eq!(head.provenance.release, "cli/v0.10.0+1");

        let old = TemplateSource::open(&root, Some("cli/v0.9.0")).unwrap();
        assert_eq!(says(&old), "0.9.0");
        assert_eq!(old.provenance.release, "cli/v0.9.0");

        let err = TemplateSource::open(&root, Some("cli/v0.12.0"))
            .err()
            .expect("no such tag")
            .to_string();
        assert!(
            err.contains("`cli/v0.12.0` names no commit") && err.contains("git fetch --tags"),
            "{err}"
        );
    }

    /// A fork that has released nothing, and a shallow clone, which has no tags.
    #[test]
    fn a_checkout_with_no_release_gives_the_commit_it_is_on() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = released(tmp.path());
        git(&root, &["tag", "-d", "cli/v0.9.0", "cli/v0.10.0"]);

        let t = TemplateSource::open(&root, None).unwrap();
        assert_eq!(says(&t), "main");
        assert_eq!(t.provenance.release, crate::provenance::UNRELEASED);
    }

    /// The pin names a commit, so the copy is what that commit holds.
    #[test]
    fn an_uncommitted_edit_is_not_copied_under_a_commit_that_lacks_it() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = released(tmp.path());
        write(&root, "sadhana/README.md", "edited");

        let t = TemplateSource::open(&root, Some("HEAD")).unwrap();
        assert_eq!(says(&t), "main");
    }

    /// Seeds are committed to the checkout after the release it is copied at, so taking them
    /// from the release would lose every one.
    #[test]
    fn the_checkouts_own_seeds_come_with_a_release() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = released(tmp.path());
        let bare = TemplateSource::open(&root, None).unwrap();
        assert_eq!(count_seeds(&tracked::under(&bare.tracked, "samudaya")), 0);

        write(&root, "samudaya/scope.md", "a constraint");
        write(&root, "samudaya/scope.rego", "its rule");
        write(&root, "samudaya/README.md", "main's words");
        commit(&root, "seeds");

        let t = TemplateSource::open(&root, None).unwrap();
        assert_eq!(says(&t), "0.10.0");
        for seed in ["samudaya/scope.md", "samudaya/scope.rego"] {
            assert!(t.tracked.iter().any(|p| p == seed), "{seed} is not copied");
            assert!(t.root().join(seed).is_file(), "{seed} is not there to copy");
        }
        assert_eq!(
            std::fs::read_to_string(t.root().join("samudaya/README.md")).unwrap(),
            "how seeds work",
            "the README is the template's, and comes from the release"
        );
    }

    #[test]
    fn the_checkout_is_removed_after_the_copy() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = released(tmp.path());
        let at = {
            let t = TemplateSource::open(&root, None).unwrap();
            t.root().to_path_buf()
        };
        assert!(!at.exists());
        let trees = Git::new(&root)
            .args(["worktree", "list", "--porcelain"])
            .run()
            .unwrap();
        assert_eq!(trees.matches("worktree ").count(), 1, "{trees}");
    }
}
