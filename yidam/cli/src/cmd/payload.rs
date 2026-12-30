//! What of the template a derived repository receives: two lists of top-level names.
//!
//! [`INHERITED`] is what `yidam clone` copies. [`NOT_INHERITED`] is what it is known to
//! withhold. Between them they name every tracked entry at the template root, and
//! `template_root.rs` fails when one is named by neither or by both.
//!
//! This file uses nothing from the rest of the crate, and has to stay that way. The lists are
//! the one statement of what a derived repository receives, so anything else that prepares a
//! copy of the template reads this file and keeps no list of its own.

/// Top-level paths a derived repository inherits: the whole of what `yidam clone` copies.
///
/// The copy is the tracked paths whose first segment is one of these names. It was the
/// tracked set minus [`NOT_INHERITED`] until #2710, and a file added at the template root
/// then shipped into every repository created after it unless somebody remembered to
/// withhold it. Now it ships nowhere until it is listed here.
///
/// The names are matched on the first segment only. `docs` is withheld and `sadhana/docs/`
/// is delivered, because step 3 of the bootstrap skill reads it.
///
/// Each entry has a fate the bootstrap protocol names, and `template_root.rs` holds every
/// path beneath them to one:
///
/// - `yidam`: the prelude is vendored in step 8 and the rest is deleted there.
/// - `sadhana` and `samudaya`: the scaffold and the seeds, consumed at genesis.
/// - `.claude`, `.gitattributes`, `.gitignore`, `AGENTS.md`, `README.md` and `mise.toml`:
///   yidam's own copies, which step 3 overwrites from `sadhana/root/`.
/// - `BOOTSTRAP.md` and `VERSIONING.md`: read during bootstrap and deleted in step 8.
/// - `LICENSE` and `mise.yidam.toml`: kept.
///
/// `yidam overlay` copies a subset of these, named in `overlay.rs`, into a repository that
/// already has a root of its own.
pub const INHERITED: &[&str] = &[
    ".claude",
    ".gitattributes",
    ".gitignore",
    "AGENTS.md",
    "BOOTSTRAP.md",
    "LICENSE",
    "README.md",
    "VERSIONING.md",
    "mise.toml",
    "mise.yidam.toml",
    "sadhana",
    "samudaya",
    "yidam",
];

/// Top-level paths a derived repository is known not to inherit.
///
/// The rule is one question asked of each entry: **does this run yidam against yidam?** A
/// derived repository has no `yidam/cli` to release, no Homebrew tap to render, no plugin
/// marketplace to publish itself to, and no extension source for an editor launch config to
/// point at. Everything here is machinery this repository operates on itself.
///
/// The copy does not read this list: it reads [`INHERITED`], and a path in neither list is
/// withheld as well. This one records that the withholding was decided. A new top-level path
/// has to be added to one of the two before `template_root.rs` passes, so nothing is left
/// out of a derived repository by accident. The list also tells `withheld_pointers.rs` which
/// documents the binary must not send a reader to.
///
/// Every entry is **tracked**. A build directory, an install prefix or an agent worktree is
/// not named here and never was: the copy is taken from `git ls-files`, so such a path is
/// not part of the template.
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
