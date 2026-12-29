use anyhow::{bail, Result};
use std::path::Path;

use super::template_source::TemplateSource;
use super::tracked;

/// Top-level paths a derived repository does not inherit.
///
/// The rule is one question asked of each entry: **does this run yidam against yidam?** A
/// derived repository has no `yidam/cli` to release, no Homebrew tap to render, no plugin
/// marketplace to publish itself to, and no extension source for an editor launch config to
/// point at. Everything here is machinery this repository operates on itself.
///
/// Every entry is **tracked**, and that is now the whole content of this list. What the copy
/// delivers is `git ls-files` minus these names (see [`super::tracked`]), so a build
/// directory, an install prefix or an agent worktree is not excluded here and never was —
/// it is simply not part of the template. The list only ever has to answer for things
/// somebody authored and committed on purpose.
///
/// It is a list of what does *not* travel rather than a list of what does, because the copy
/// is wholesale within the tracked set: a file added to this repository ships into every
/// repository created after it. `template_root.rs` asks the question of all of them, by
/// discovering the tracked set rather than restating it — this list stayed at two entries
/// for as long as nothing looked (#807).
///
/// Two of them carry their own argument, and it is not "yidam's machinery":
///
/// - `docs` documents yidam, not the repository being created. `sadhana/docs/` is a
///   different directory at a different depth and must ship — step 3 of the bootstrap skill
///   reads it — which is why these exclusions are top-level only.
/// - `examples` holds a whole worked corpus, its own `.yidam/corpus`, catalog, decisions and
///   skills. Copying it deposits a foreign domain's nodes into a repository at the moment of
///   its creation, before it has an ontology of its own. A newcomer reads the example in
///   yidam; they do not inherit it.
///
/// `.github` is one entry and twelve files. #589 found five of yidam's own workflows
/// surviving genesis and fixed it by having step 3 replace the *workflows directory*
/// wholesale — which left `.github/actions/`, `.github/scripts/`, `.github/dependabot.yml`
/// and an ISSUE_TEMPLATE that files findings against **this** repository in every derived
/// repository. Not one of them is a workflow, so the fix that named workflows did not reach
/// them. Step 3 still replaces the directory in empty-repo mode. In existing-repo mode the
/// workflows are the target's own, and step 3 adds beside them and deletes nothing (#3112).
///
/// `.oxlintrc.json` is the linter contract for three npm packages, all of which live under
/// `yidam/` — which the bootstrap skill deletes. Excluding it leaves no dangling `extends`
/// behind, because the configs that extend it do not survive genesis either. A derived
/// repository has no `package.json` and no TypeScript at all; the file would configure a
/// linter for nothing.
///
/// `rust-toolchain.toml` is yidam's toolchain, stated once (#1632). A derived repository builds
/// no Rust until it grows a `crates/` workspace, and the file is not inert there: rustup reads
/// it from every directory beneath it, so it would download yidam's compiler into any checkout
/// that ran `cargo`, and win over the `@stable` the derived workflows install. A repository
/// that grows crates chooses its own toolchain then, as `sadhana/root/mise.toml` says.
///
/// What is deliberately absent: `BOOTSTRAP.md` and `VERSIONING.md`. Both are yidam's, both
/// are read during bootstrap — the first is the entry prompt that starts it — and the vendor
/// step in step 8 deletes them once they have been used. Shipping a file the protocol
/// consumes is not the same as leaking one it never names.
pub const NOT_INHERITED: &[&str] = &[
    ".agents",
    ".changes",
    ".claude-plugin",
    ".config",
    ".github",
    ".oxlintrc.json",
    ".vscode",
    "deny.toml",
    "docs",
    "examples",
    "install.sh",
    "release.sh",
    "render-formula.sh",
    "render-manifest.sh",
    "rust-toolchain.toml",
    "scripts",
    "server.json",
];

/// What makes a directory the template lives in `paths.rs`, beside the refusal that also asks
/// it (#1888); `clone` and `overlay` ask it through [`require_template_root`] as before.
pub use crate::paths::TEMPLATE_MARKERS;

/// Refuse a source that is not the yidam template.
///
/// Both commands that copy the template ask this, because both derive their source from
/// [`repo_root`] — the toplevel of whatever repository the shell is standing in — and neither
/// can tell on its own whether that is the template or the caller's own project. `clone` has
/// asked since #913; `overlay` did not, and in an ordinary project it copied nothing, wrote a
/// pin to a repository the tree had no copy of, and printed a success banner and three next
/// steps over it (#1033).
///
/// `command` and `remedy` are the two halves that differ. The remedy differs because the
/// commands take their target differently: `clone` writes a new directory, so `cd`-ing into a
/// fresh checkout loses nothing, while `overlay` writes into a repository that already exists
/// somewhere else — a reader who ran `yidam overlay .` cannot follow a remedy ending in `cd`
/// and then run the same `.` again.
pub(super) fn require_template_root(root: &Path, command: &str, remedy: &str) -> Result<()> {
    let missing: Vec<String> = crate::paths::missing_template_markers(root)
        .into_iter()
        .map(|m| format!("`{m}/`"))
        .collect();
    if missing.is_empty() {
        return Ok(());
    }
    let expected = TEMPLATE_MARKERS
        .iter()
        .map(|m| format!("`{m}/`"))
        .collect::<Vec<_>>()
        .join(" and ");
    bail!(
        "not a yidam template checkout: {} has no {}\n  \
         `{}` copies the directory it is run from, and the template is the yidam \
         repository itself — the one carrying {}. Run it from a checkout of that:\n{}\n  \
         A repository derived from the template is not one: bootstrap vendors the prelude \
         and deletes both directories at genesis, so a derived repository cannot be a \
         source again. To move a corpus, copy the corpus.",
        root.display(),
        missing.join(" or "),
        command,
        expected,
        remedy,
    )
}

/// What `clone` tells a reader to run instead: a checkout of the template, then the command
/// they already had, whose target is a directory that does not exist yet either way.
const CLONE_REMEDY: &str = "      git clone https://github.com/goedelsoup/yidam && cd yidam";

pub fn clone(target: &Path, git_ref: Option<&str>) -> Result<()> {
    if target.exists() {
        bail!("target already exists: {}", target.display());
    }

    let root = crate::paths::working_root()?;
    crate::projection::refuse_if_projection(&root, "clone")?;
    require_template_root(&root, "clone", CLONE_REMEDY)?;
    let template = TemplateSource::open(&root, git_ref)?;

    println!("Copying template → {} …", target.display());
    let copied = tracked::copy_into(template.root(), target, &template.tracked, NOT_INHERITED)?;

    let provenance = &template.provenance;
    provenance.write(target)?;
    println!(
        "Pinned to yidam {} ({})",
        &provenance.commit[..provenance.commit.len().min(8)],
        provenance.release
    );

    if !crate::git::Git::new(target)
        .args(["init", "-q"])
        .succeeded()
    {
        bail!("git init failed in {}", target.display());
    }

    // mise trust is best-effort — not all environments have mise
    let _ = std::process::Command::new("mise")
        .args(["trust", "-q"])
        .current_dir(target)
        .status();

    println!(
        "yidam template copied to {} ({copied} tracked file(s))",
        target.display()
    );
    println!();
    print!("{}", next_steps(target));
    Ok(())
}

/// The by-hand route's page. A URL rather than a path: `docs/` is in [`NOT_INHERITED`], so
/// the clone does not carry the page it would name. The same URL the `starting-a-corpus`
/// skill links to.
const FIRST_CORPUS_BY_HAND_URL: &str = "https://goedelsoup.github.io/yidam/first-corpus-by-hand/";

/// What `clone` ends with (#2269): the two ways out of the state it leaves, a pin and no
/// `.yidam/`. The agent route is [`crate::paths::BOOTSTRAP_REMEDY`], the sentence a gate run
/// in the clone refuses with, so the two cannot name different next steps.
fn next_steps(target: &Path) -> String {
    let target = target.display();
    format!(
        "Next steps — either:\n  \
         1. With an agent: cd {target}. {remedy}\n  \
         2. By hand, no agent: cd {target} and follow\n     \
         {FIRST_CORPUS_BY_HAND_URL}\n",
        remedy = crate::paths::BOOTSTRAP_REMEDY,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A minimal template checkout: the two marker directories, a commit, and the kind of
    /// gitignored debris a real working tree accumulates beside them.
    fn template(root: &Path, extras: &[(&str, &str)]) {
        let write = |rel: &str, body: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, body).unwrap();
        };
        write("yidam/prelude/GRAPH.md", "the graph");
        write("sadhana/root/README.md", "the scaffold");
        write("sadhana/docs/README.md", "read by step 3");
        write("docs/rfcs/0001.md", "yidam's own");
        write("LICENSE", "MIT");
        for (rel, body) in extras {
            write(rel, body);
        }
        // `git::fixture`, not a local spawn: a fixture that ran through the runner could
        // build a repository that hides a bug in it, which is why the fixtures are their
        // own module rather than a caller of `Git` (#929).
        crate::git::fixture::init(root);
        crate::git::fixture::commit(root, "seed");
    }

    #[test]
    fn the_copy_is_the_tracked_set_minus_the_exclusions() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("yidam");
        let dst = tmp.path().join("derived");
        std::fs::create_dir_all(&root).unwrap();
        template(&root, &[]);

        let tracked = tracked::paths(&root).unwrap();
        tracked::copy_into(&root, &dst, &tracked, NOT_INHERITED).unwrap();

        assert!(dst.join("yidam/prelude/GRAPH.md").exists());
        assert!(dst.join("LICENSE").exists());
        assert!(
            dst.join("sadhana/docs/README.md").exists(),
            "`sadhana/docs/` is a different directory at a different depth from the excluded \
             `docs/`, and step 3 reads it"
        );
        assert!(!dst.join("docs").exists(), "root docs/ should be skipped");
    }

    /// The reported case. `.claude/worktrees/` was 1,436 files and 14 MB of the 22.7 MB a
    /// clone delivered — gitignored the whole time, and invisible to a copy that walked the
    /// filesystem and subtracted names.
    #[test]
    fn nothing_git_does_not_track_travels() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("yidam");
        let dst = tmp.path().join("derived");
        std::fs::create_dir_all(&root).unwrap();
        template(
            &root,
            &[(".gitignore", ".claude/worktrees/\n.local/\nbuild-out/\n")],
        );

        // Written after the commit, so git tracks none of it.
        for rel in [
            ".claude/worktrees/task/corpus.yml",
            ".local/bin/yidam",
            "build-out/blob",
            "untracked-note.md",
        ] {
            let path = root.join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "not the template").unwrap();
        }

        let tracked = tracked::paths(&root).unwrap();
        tracked::copy_into(&root, &dst, &tracked, NOT_INHERITED).unwrap();

        for rel in [
            ".claude/worktrees",
            ".local",
            "build-out",
            "untracked-note.md",
        ] {
            assert!(
                !dst.join(rel).exists(),
                "`{rel}` is not tracked and is not part of the template, but it was copied"
            );
        }
        // The paired assertion: a copy that delivered nothing would satisfy the loop above.
        assert!(dst.join("yidam/prelude/GRAPH.md").exists());
    }

    /// `build-out/` in the fixture above is the assertion a name list cannot make. Nothing
    /// names it, no `CACHEDIR.TAG` marks it, and it is excluded anyway — being untracked is
    /// now the whole of the rule, so there is no fourth convention waiting to be found.
    #[test]
    fn an_unnamed_build_directory_needs_no_convention_to_be_excluded() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path().join("yidam");
        let dst = tmp.path().join("derived");
        std::fs::create_dir_all(&root).unwrap();
        template(&root, &[]);
        std::fs::create_dir_all(root.join("build-out")).unwrap();
        std::fs::write(root.join("build-out/blob"), "output").unwrap();

        let tracked = tracked::paths(&root).unwrap();
        tracked::copy_into(&root, &dst, &tracked, NOT_INHERITED).unwrap();

        assert!(!dst.join("build-out").exists());
    }

    #[test]
    fn a_checkout_carrying_both_markers_is_a_template() {
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join("yidam/prelude")).unwrap();
        std::fs::create_dir_all(tmp.path().join("sadhana")).unwrap();
        require_template_root(tmp.path(), "clone", CLONE_REMEDY).expect("both markers present");
    }

    /// The quickstart's own trap: §3 leaves the reader in a copy of `examples/streamflow`
    /// and §4 says `yidam clone ~/my-corpus`. That directory has a `.yidam/` and neither
    /// marker, and the refusal has to name what it was looking for.
    #[test]
    fn a_corpus_is_not_a_template() {
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".yidam/corpus")).unwrap();

        let err = require_template_root(tmp.path(), "clone", CLONE_REMEDY)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("yidam/prelude"),
            "the refusal must name the checkout it expected: {err}"
        );
        assert!(
            err.contains("sadhana"),
            "both markers belong in the message: {err}"
        );
    }

    /// A derived repository: bootstrap deleted `yidam/` and consumed `sadhana/`, so the
    /// marker that survives is neither of them. Cloning it again would copy a corpus.
    #[test]
    fn a_derived_repository_is_not_a_template() {
        let tmp = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(tmp.path().join(".yidam/corpus")).unwrap();
        std::fs::write(tmp.path().join(".yidam.toml"), "[yidam]\n").unwrap();

        assert!(require_template_root(tmp.path(), "clone", CLONE_REMEDY).is_err());
    }

    #[test]
    fn an_empty_directory_is_not_a_template() {
        let tmp = tempfile::TempDir::new().unwrap();
        assert!(require_template_root(tmp.path(), "clone", CLONE_REMEDY).is_err());
    }

    // ── #2269: clone ends with what to do next ───────────────────────────────────────────

    #[test]
    fn the_next_steps_name_both_routes_and_the_target() {
        let target = Path::new("/somewhere/derived");
        let text = next_steps(target);
        assert_eq!(
            text.matches("cd /somewhere/derived").count(),
            2,
            "each route starts in the clone, and names it: {text}"
        );
        assert!(text.contains("BOOTSTRAP.md"), "{text}");
        assert!(text.contains(FIRST_CORPUS_BY_HAND_URL), "{text}");
    }

    /// The drift this guards: a gate run in the fresh clone and `clone`'s own last lines
    /// naming different next steps. Both are checked against the constant, through the real
    /// refusal on a directory in the state `clone` leaves (a pin, the markers, no `.yidam/`).
    #[test]
    fn the_agent_route_is_the_sentence_the_refusal_prints() {
        let tmp = tempfile::TempDir::new().unwrap();
        crate::git::fixture::git(tmp.path(), &["init", "-q"]);
        for marker in crate::paths::TEMPLATE_MARKERS {
            std::fs::create_dir_all(tmp.path().join(marker)).unwrap();
        }
        std::fs::write(tmp.path().join(crate::provenance::MANIFEST), "").unwrap();

        let refusal = crate::paths::require_yidam_repo(tmp.path())
            .unwrap_err()
            .to_string();
        assert!(refusal.contains("not bootstrapped yet"), "{refusal}");
        assert!(
            refusal.contains(crate::paths::BOOTSTRAP_REMEDY),
            "the refusal no longer prints the shared sentence: {refusal}"
        );
        assert!(next_steps(tmp.path()).contains(crate::paths::BOOTSTRAP_REMEDY));
    }

    /// The URL is the docs site's slug for a page in this repository's `docs/`. Renaming the
    /// page would leave `clone` pointing at a 404, and nothing else here reads the URL.
    #[test]
    fn the_by_hand_url_names_a_page_that_exists() {
        let slug = FIRST_CORPUS_BY_HAND_URL
            .trim_end_matches('/')
            .rsplit('/')
            .next()
            .unwrap();
        let page = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs")
            .join(format!("{slug}.md"));
        assert!(
            page.is_file(),
            "`clone` sends readers to {FIRST_CORPUS_BY_HAND_URL}, and {} is not there",
            page.display()
        );
    }
}

/// `yidam clone`'s arguments (#1629). No `--root`: the template is the checkout the shell is
/// standing in, and the target is named positionally.
#[derive(clap::Args, Debug)]
pub struct CloneArgs {
    /// Directory to create (must not already exist)
    target: std::path::PathBuf,
    /// Copy the template at this tag, branch or commit of the checkout, not at its newest
    /// release. `HEAD` is the commit the checkout is on; uncommitted changes are left out
    #[arg(long = "ref", value_name = "REF")]
    git_ref: Option<String>,
}

impl CloneArgs {
    /// Run `yidam clone` as these arguments ask.
    pub fn run(self) -> Result<()> {
        clone(&self.target, self.git_ref.as_deref())
    }
}

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::CloneArgs;

    #[derive(Parser)]
    struct CloneArgsHarness {
        #[command(flatten)]
        args: CloneArgs,
    }

    fn clone_args(argv: &[&str]) -> Result<CloneArgs, clap::Error> {
        CloneArgsHarness::try_parse_from(std::iter::once("clone").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn clone_declares_its_target_and_a_ref() {
        let declared = crate::cmd::args::declared::<CloneArgsHarness>();
        assert_eq!(declared.len(), 2, "{declared:?}");
        assert_eq!(
            declared[0],
            "<TARGET> required — Directory to create (must not already exist)"
        );
        assert!(declared[1].starts_with("--ref"), "{declared:?}");
    }

    #[test]
    fn clone_target_lands_in_its_field() {
        let a = clone_args(&["there"]).unwrap();
        assert_eq!(a.target, Path::new("there"));
        assert!(a.git_ref.is_none());
        let a = clone_args(&["there", "--ref", "HEAD"]).unwrap();
        assert_eq!(a.git_ref.as_deref(), Some("HEAD"));
    }

    #[test]
    fn clone_needs_one_target() {
        let e = clone_args(&[]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::MissingRequiredArgument);
        let e = clone_args(&["there", "elsewhere"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::UnknownArgument);
    }

    #[test]
    fn clone_takes_no_root() {
        let e = clone_args(&["--root", "here", "there"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::UnknownArgument);
    }
}
