//! `yidam phase` — a phase declares what it began from, and says so after an interruption.
//!
//! `prelude/PHASES.md` has specified a phase as a branch, a declared input state, a body of
//! agent work and a `--no-ff` merge since long before anything could hold one. Nothing did.
//! `cmd/phases.rs` derived a phase's state from its ref's namespace, so *active* meant *a ref
//! matching a glob*: a phase whose run died halfway through and a phase somebody opened this
//! morning were the same row, and neither the repository nor a reader could tell them apart.
//!
//! Three verbs, and the division between them is RFC-0026's:
//!
//! | verb | what it does | what it writes |
//! |---|---|---|
//! | `start` | opens `phase/<slug>` and snapshots the input state | one `scaffold:` commit |
//! | `run` | invokes the manifest's plan, recording steps as they complete | one `scaffold:` commit per step, plus whatever the step itself lands |
//! | `settle` | refreshes the REGEN blocks, checks the phase produced outputs and drafts the merge subject | **no commit** — it stages the refreshed blocks and moves no ref |
//! | `settle --merge` | the same, then writes what it drafted | the `--no-ff` merge under `yidam phase`, carrying the refreshed blocks |
//!
//! # `settle` prepares; `--merge` writes only what it checked
//!
//! `phase:` is an **epistemic** verb. Deciding that a phase is finished is a person's act, and
//! `settle` without a flag hands that decision back. `--merge` is the owner's decision on
//! #1438: once a person has decided, the tool may write the merge. [`write_merge`] holds the
//! licence to a merge that introduces nothing but what `regen` derives from the tip — see its
//! doc, and PHASES.md for the Article V check.
//!
//! # `settle` runs `regen`, stages the result, and refuses to close over a stale block
//!
//! Closing a phase requires the REGEN blocks to be current — `regen --check` is a CI gate —
//! and nothing here did it, so every repository did it by hand, one `regen: refresh` commit
//! before the phase commit: 101 of 118 phase commits in the reporting corpus (#1066). Now
//! `settle` asks the same question `regen --check` asks, through the same generator list;
//! refreshes what is stale; stages it; and asks again. A block still stale after that, or a
//! block no generator writes, is *not ready* with the remedy `regen --check` would have
//! printed, rather than a merge that fails its first build.
//!
//! **Staged, not committed.** Without `--merge`, a person writes the merge, and `git merge
//! --no-ff` refuses a dirty index, so by hand the refresh is committed *before* the merge and
//! on the phase branch — the sequence `settle` prints. The commit is the person's, beside the
//! merge that is theirs already, and the invariant `settle_authors_no_commit_and_moves_no_ref`
//! pins stays exactly what it says. With `--merge` there is no such commit: [`write_merge`]
//! builds the merge from the index, so the refresh rides in the merge (RFC-0054 §2.1).
//!
//! **Only from a checkout that is the commit.** A block is generated from the tree, and
//! `--check` in CI reads the commit's tree; a refresh from a working tree that differs from
//! `HEAD` — behind it by what `phase run` landed, or ahead of it by an edit in progress —
//! would stage content the gate will call stale. So a stale block found over a dirty
//! checkout is reported with the sync, and nothing is refreshed.
//!
//! The limit is not invented here. `cmd/due.rs` already reached it, of the phase clock:
//!
//! > A person. Merging a phase, or abandoning it, is not a mechanical consequence of a
//! > finding.
//!
//! So `settle` validates, drafts a vocabulary-checked subject, and hands back, which
//! `tests/suite/phase_record.rs`'s `settle_authors_no_commit_and_moves_no_ref` pins. `--merge`
//! writes the merge only after a person has asked for it.
//!
//! # Why `start` writes a `scaffold:` commit rather than a file
//!
//! RFC-0028 §3 makes the record authoritative for state *"where a run record exists **for a
//! ref**"*. `yidam phases` reads remote-tracking refs — the shape a fresh CI clone has — so a
//! record that lived only in a working tree would answer for one branch and leave every other
//! phase in the repository ref-inferred forever.
//!
//! `scaffold:` is GRAPH.md's *"structure created"*, and it is **operational**: the pipeline
//! advanced and no understanding changed. That keeps the invariant above untouched, because
//! the one verb this layer might have wanted is the one only a person may write.
//!
//! # The commit lands on the branch; the checkout does not move
//!
//! Inherited whole from `cmd/propose/write.rs`, for RFC-0026 §5's four properties: this
//! touches neither the working tree nor `.git/index`, it is safe to run mid-edit, it writes
//! objects and one ref, and it separates author from committer so the record says the tool
//! wrote it and a person invoked it.
//!
//! The consequence is the one `cmd/run` states rather than discovers: after `phase start` you
//! are still on the branch you were on, and `phase/<slug>` stands one commit ahead of it. The
//! report says so and names the `git switch` that takes you there. A command that updated the
//! checkout would fail halfway on a dirty tree and leave somebody's work somewhere they did
//! not put it, which is why `propose` went onto a temporary index in the first place.

pub mod record;

use std::collections::HashMap;
use std::fmt::Write as _;
use std::path::Path;

use anyhow::{bail, Context, Result};
use clap::Subcommand;

use crate::capabilities::{Manifest, MANIFEST};
use crate::cmd::propose::write::{
    branch_tip, commit_tree, current_branch, git, head, short_of, swap_branch, Swap, TempIndex,
};
use crate::cmd::run::receipt::sha256;
use crate::paths::require_yidam_repo;
use crate::report::Format;
use record::{Input, Record, Step};

/// The author every commit `yidam phase` writes carries.
///
/// A third tool writes commits here now. `cmd/run` records why the field is a parameter at
/// all: *a log that called them the same author would have lost the only distinction the
/// field exists to make.* `propose` drafts what a person may merge, `run` advances the
/// pipeline, and this opens and records a phase — three licences, three authors.
fn who() -> crate::git::Author {
    crate::git::author("phase")
}

/// The namespace `PHASES.md` defines a phase in. One phase, one branch.
const PHASE_PREFIX: &str = "phase/";

#[derive(Debug, Subcommand)]
pub enum PhaseCommand {
    /// Open `phase/<name>` and snapshot the state the phase begins from
    ///
    /// The snapshot is RFC-0026 §1's input state — the commit, the manifest digest and the
    /// config digest — plus the kuten revision the declared type was validated against, so
    /// that a phase resumed across a re-vendor is detectable by comparing two fields.
    ///
    /// Writes objects and one ref. The working tree, the index and HEAD are untouched, so it
    /// is safe to run mid-edit; the report names the `git switch` that takes you there.
    Start {
        /// The phase name, in kebab-case — `outcome-axis`, `the-local-half`
        name: String,
        /// The phase type, checked against the vendored kuten's list where one is held
        #[arg(long = "type", value_name = "TYPE")]
        kind: String,
        /// The baseline to branch from, by name: `main`, or an elector's `ma/<name>`
        ///
        /// For a checkout on a detached HEAD, which has no branch to read the baseline from, and
        /// where `main` is checked out in another worktree. HEAD must stand at that branch's tip,
        /// because the snapshot is of this checkout. Nothing is switched.
        #[arg(long, value_name = "BRANCH")]
        from: Option<String>,
        /// Output format. `json` emits the machine-readable report contract (RFC-0016)
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Invoke this phase's plan, recording each step in the phase record as it completes
    ///
    /// Resumable: a step already recorded is not re-invoked, so a run killed partway
    /// completes rather than restarts. Until every step of the resolved plan is recorded the
    /// phase reads as `interrupted` in `yidam phases` and in `yidam status`. A step this binary
    /// does not invoke, and any step after one, is left out of the plan and reported as refused.
    Run {
        /// Resolve the plan and report what is left, invoking nothing and writing nothing
        #[arg(long)]
        dry_run: bool,
        /// Output format. `json` emits the machine-readable report contract (RFC-0016)
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
    /// Check this phase produced outputs and draft the merge subject; `--merge` writes it
    ///
    /// Without `--merge`, authors nothing: it prints the merge for a person to run. With it,
    /// writes the `--no-ff` merge onto the baseline under the `yidam phase` author, only when
    /// the phase is ready and the baseline is an ancestor of it, so the merged tree is the one
    /// checked here and nothing is resolved (PHASES.md, #1452).
    Settle {
        /// Write the merge: the `regen:` commit first when blocks are staged, then the merge,
        /// then switch to the baseline and delete the phase branch
        #[arg(long)]
        merge: bool,
        /// The baseline to settle onto, by name, where the phase's record cannot say
        ///
        /// For a phase that an older yidam opened in a repository with `ma/*` branches, and for
        /// one whose baseline has been renamed. Refused where it disagrees with a record whose
        /// baseline still exists.
        #[arg(long, value_name = "BRANCH")]
        baseline: Option<String>,
        /// With `--merge`, what the phase produced — replaces the drafted tally in the subject
        #[arg(long, value_name = "TEXT", requires = "merge")]
        summary: Option<String>,
        /// Output format. `json` emits the machine-readable report contract (RFC-0016)
        #[arg(long, value_enum, default_value_t = Format::Text)]
        format: Format,
    },
}

pub fn run(sub: PhaseCommand) -> Result<()> {
    match sub {
        PhaseCommand::Start {
            name,
            kind,
            from,
            format,
        } => start(&name, &kind, from.as_deref(), format),
        PhaseCommand::Run { dry_run, format } => run_phase(dry_run, format),
        PhaseCommand::Settle {
            merge,
            baseline,
            summary,
            format,
        } => settle(baseline.as_deref(), merge.then_some(summary), format),
    }
}

// ── the kuten the type is validated against ───────────────────────────────────

/// What this repository declares about phase types, and at which revision.
///
/// Every field is optional because no repository holds a kuten today — 0 of 18 derived corpora
/// at A0 — and a layer that refused to open a phase without one would be unusable in every
/// repository that exists.
#[derive(Debug, Default)]
struct Held {
    name: Option<String>,
    revision: Option<u32>,
    /// The valid types, where the held profile declares them. **Never a default list.**
    /// RFC-0028 Erratum 1 struck the no-kuten default for the reason that implementing it is
    /// the only way to create the artefact the section objects to — a phase-type list
    /// compiled into this binary.
    types: Option<Vec<String>>,
}

impl Held {
    fn of(decl: crate::kuten::Declaration, profile: Option<&crate::kuten::Profile>) -> Self {
        Self {
            types: profile
                .and_then(|p| p.phases.as_ref())
                .map(|p| p.types.clone()),
            name: Some(decl.name),
            revision: Some(decl.revision),
        }
    }
}

/// The kuten this checkout holds, which `run` and `settle` compare a record's against.
fn held_kuten(root: &Path) -> Result<Held> {
    let Some(decl) = crate::kuten::read_declaration(root)? else {
        return Ok(Held::default());
    };
    let profile = crate::kuten::read_profile(root, &decl.name)?;
    Ok(Held::of(decl, profile.as_ref()))
}

impl Held {
    /// Refuse a type the vendored kuten does not declare.
    ///
    /// RFC-0028 §3 puts the enforcing consumer here: *"the enforcing consumer stays where this
    /// section already puts it — #473's `phase start`, validating a declared type against the
    /// vendored list."* Against the **vendored** list, never the template's current one, which
    /// is §2's rule and A0's whole retraction: a repository whose vendored prelude could not
    /// have known about a type has not declined to use it.
    fn validate(&self, kind: &str) -> Result<()> {
        let Some(types) = self.types.as_deref().filter(|t| !t.is_empty()) else {
            return Ok(());
        };
        if types.iter().any(|t| t == kind) {
            return Ok(());
        }
        bail!(
            "`{kind}` is not a phase type the vendored kuten declares.\n  \
             {} declares: {}\n  \
             The list is the one this repository vendored, not yidam's current one — see \
             .yidam/decisions/kuten.yml.",
            self.name.as_deref().unwrap_or("the kuten"),
            types.join(", ")
        )
    }
}

// ── start ─────────────────────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize)]
struct StartReport {
    phase: String,
    r#type: String,
    branch: String,
    /// The branch the phase begins from: the one `start` was invoked on, which is still the
    /// checkout (see the module doc), or the one `--from` named.
    from: String,
    /// Whether this checkout is on no branch, so the text cannot say it is still on `from`.
    #[serde(skip)]
    detached: bool,
    commit: String,
    record: String,
    input: Input,
}

/// Whether a name is already the kebab-case `PHASES.md` prescribes.
///
/// Refused rather than kebab-ified, which is this repository's rule wherever a guess is
/// available: the slug is a ref name, a file stem and a record's identity at once, and a
/// command that quietly renamed what it was given would make those three agree with each
/// other and with nothing the person typed.
fn is_kebab(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && !name.ends_with('-')
        && !name.contains("--")
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

fn kebab(name: &str) -> String {
    crate::slug::slug(name, crate::slug::Cap::None, "")
}

fn branch_exists(root: &Path, branch: &str) -> bool {
    git(
        root,
        None,
        &[
            "show-ref",
            "--verify",
            "--quiet",
            &format!("refs/heads/{branch}"),
        ],
        None,
    )
    .is_ok()
}

/// Whether `name` is an elector's position, `ma/<name>`.
pub(crate) fn is_position(name: &str) -> bool {
    name.strip_prefix("ma/").is_some_and(|n| !n.is_empty())
}

/// Whether `name` is a branch PHASES.md settles a phase onto.
fn is_baseline(root: &Path, name: &str) -> Result<bool> {
    Ok(is_position(name) || crate::git::read_base_branch(root)?.as_deref() == Some(name))
}

/// The baseline a phase begins from: the branch checked out, or the one `--from` names.
///
/// A detached HEAD is never read as a baseline, even at `main`'s own commit. Which branch a
/// phase settles onto is what `main` and `ma/<name>` differ in, and both can stand at one commit,
/// so the person says. `--from` moves nothing: a baseline checked out in another worktree cannot
/// be checked out here, and does not have to be (#2563).
///
/// A named baseline must stand at HEAD. The record states what HEAD's commit holds and the phase
/// branches from it, so a baseline standing elsewhere would not be what the phase began from.
fn baseline_for(root: &Path, named: Option<&str>, slug: &str, kind: &str) -> Result<String> {
    let Some(named) = named else {
        if let Some(branch) = current_branch(root) {
            return Ok(branch);
        }
        let base = crate::git::base_branch(root).unwrap_or_else(|| "<baseline>".into());
        bail!(
            "HEAD is detached, so nothing here says which baseline this phase branches from.\n  \
             PHASES.md branches a phase from `main`, or from the elector's `ma/<name>` position. \
             Name it, and no checkout moves:\n\n    \
             yidam phase start {slug} --type {kind} --from {base}"
        );
    };
    if !is_baseline(root, named)? {
        bail!(
            "`{named}` is not a baseline — PHASES.md branches a phase from `main`, or from the \
             elector's `ma/<name>` position.\n  Name one of those with `--from`."
        );
    }
    let Some(tip) = branch_tip(root, named) else {
        bail!(
            "there is no local branch `{named}` to branch a phase from.\n  \
             `git branch --list main 'ma/*'` lists the baselines here."
        );
    };
    let (at, short) = head(root)?;
    if tip != at {
        bail!(
            "this checkout is at {short}, and {named} is at {}. The phase would begin from \
             {short}, which is not {named}.\n  \
             Move this checkout there first, which moves no branch:\n\n    \
             git switch --detach {named}\n    \
             yidam phase start {slug} --type {kind} --from {named}",
            short_of(root, &tip)
        );
    }
    Ok(named.to_string())
}

pub fn start(name: &str, kind: &str, from: Option<&str>, format: Format) -> Result<()> {
    let root = crate::paths::working_corpus()?;
    require_yidam_repo(&root)?;
    crate::projection::refuse_if_projection(&root, "phase start")?;

    let slug = name.strip_prefix(PHASE_PREFIX).unwrap_or(name);
    if !is_kebab(slug) {
        let suggestion = kebab(slug);
        bail!(
            "`{slug}` is not a phase name — PHASES.md names a phase in kebab-case, and the \
             name is the ref, the record's file stem and its identity at once.\n  \
             Did you mean `{suggestion}`?"
        );
    }
    let branch = format!("{PHASE_PREFIX}{slug}");
    if branch_exists(&root, &branch) {
        // One branch, one worktree: `git switch` is refused where another holds it.
        let next = match crate::worktree::holding(&root, &branch) {
            Some(at) => format!("continue it in the worktree at {}", at.display()),
            None => format!("`git switch {branch}` to continue it"),
        };
        bail!(
            "{branch} already exists — a phase is opened once.\n  \
             Read it with `yidam phases`, or {next}."
        );
    }

    let (parent, short_parent) = head(&root)?;
    let mut at = AtCommit::new(&root, &parent);
    let held = at.kuten()?;
    // A type the working tree's list has and the commit's lacks is refused, and the note is why.
    held.validate(kind)
        .inspect_err(|_| at.note(&short_parent))?;

    let from = baseline_for(&root, from, slug, kind)?;
    // Settling deletes the branch and leaves the record on the baseline, so a free branch name is
    // not a free record (#3361).
    if let Some(read) = record::held(&root, &parent, slug)? {
        let taken = format!(
            "{from} already holds the record of a phase named `{slug}`, at {}. Settling another \
             phase of that name would replace it.\n  \
             Open this one under another name: `yidam phase start <name> --type {kind}`. Nothing \
             was written.",
            record::path(slug)
        );
        return Err(match read {
            Ok(()) => anyhow::anyhow!(taken),
            Err(why) => why.context(taken),
        });
    }
    let still_on = current_branch(&root);

    let input = Input {
        commit: parent.clone(),
        // The branch checked out may be no baseline at all, and then there is none to record.
        baseline: is_baseline(&root, &from)?.then(|| from.clone()),
        manifest_sha256: at.digest(MANIFEST)?,
        config_sha256: at.digest(".yidam/config.toml")?,
        kuten: held.name.clone(),
        kuten_revision: held.revision,
    };
    let rec = Record::opened(slug, kind, input);
    let subject = format!("scaffold: phase {slug} — {kind} opened at {short_parent}");
    let message = start_message(&subject, &rec, &from, still_on.as_deref() == Some(&from));
    let sha = land(&root, &branch, &parent, None, &rec, &message)?;
    at.note(&short_parent);

    let report = StartReport {
        phase: slug.to_string(),
        r#type: kind.to_string(),
        branch,
        from,
        detached: still_on.is_none(),
        commit: short_of(&root, &sha),
        record: record::path(slug),
        input: rec.input,
    };
    crate::report::finish(&root, format, report, |r| println!("{}", render_start(r)))
}

fn start_message(subject: &str, rec: &Record, from: &str, checked_out: bool) -> String {
    let mut body = format!("{subject}\n\n");
    let _ = writeln!(
        body,
        "The input state this phase begins from, so that an interrupted one is legible and\n\
         `has this already run against this corpus` is an equality check.\n"
    );
    let _ = writeln!(body, "  commit    {}", rec.input.commit);
    let _ = writeln!(
        body,
        "  manifest  sha256:{}",
        &rec.input.manifest_sha256[..16]
    );
    let _ = writeln!(
        body,
        "  config    sha256:{}",
        &rec.input.config_sha256[..16]
    );
    match (&rec.input.kuten, rec.input.kuten_revision) {
        (Some(k), Some(r)) => {
            let _ = writeln!(body, "  kuten     {k} revision {r}");
        }
        _ => {
            let _ = writeln!(
                body,
                "  kuten     none declared — the type is recorded and validated against nothing"
            );
        }
    }
    let still = if checked_out {
        "which is still checked out"
    } else {
        "which this checkout stood at and was not on"
    };
    let _ = write!(
        body,
        "\nOperational: the pipeline advanced and no understanding changed. Branched from\n\
         {from}, {still} — nothing in the working tree or the index moved.\n"
    );
    body
}

fn render_start(r: &StartReport) -> String {
    let mut out = format!(
        "Opened {} — {} phase, at {}\n\n",
        r.branch,
        r.r#type,
        &r.input.commit[..7]
    );
    let _ = writeln!(out, "  {}  {}", r.commit, r.record);
    let still = if r.detached {
        format!(
            "Branched from {}. This checkout is still on a detached HEAD.",
            r.from
        )
    } else {
        format!("You are still on {}.", r.from)
    };
    let _ = write!(
        out,
        "\n{still} Continue the phase with:\n\n  git switch {}\n",
        r.branch
    );
    out
}

// ── the branch a phase command acts on ────────────────────────────────────────

/// The phase the checkout is standing in, and its record.
///
/// Both `run` and `settle` act on *this* phase rather than on a named one, which is
/// `PHASES.md`'s model rather than a convenience: one phase, one branch, and the branch you
/// are on is the phase you are in. A `--phase <name>` flag would let a run land steps on a
/// branch nobody was looking at.
fn current_phase(root: &Path) -> Result<(String, String, Record)> {
    let Some(branch) = current_branch(root) else {
        bail!(
            "HEAD is detached, so this checkout is on no phase branch.\n  {}",
            crate::worktree::from_detached(root)
        );
    };
    let Some(slug) = branch.strip_prefix(PHASE_PREFIX).map(str::to_string) else {
        bail!(
            "`{branch}` is not a phase branch — PHASES.md defines a phase in the `phase/*` \
             namespace.\n  Open one with `yidam phase start <name> --type <type>`."
        );
    };
    // Read out of `HEAD` rather than off the working tree, and the difference is not
    // fastidiousness. Every commit this module lands moves the ref and leaves the checkout
    // where it was — RFC-0026 §5's four properties, inherited from `cmd/propose/write.rs` —
    // so after one step of a run the file on disk is the record from *before* that step. A
    // resumption that read it would re-invoke work it had already recorded, which is the
    // failure this whole surface exists to prevent.
    let Some(rec) = record::read(root, "HEAD", &slug)? else {
        bail!(
            "{branch} carries no phase record at {} — it was opened by hand rather than by \
             `yidam phase start`, so nothing snapshotted what it began from.\n  \
             Open a recorded phase with `yidam phase start <name> --type <type>`.",
            record::path(&slug)
        )
    };
    Ok((branch, slug, rec))
}

/// The files a phase's input state is read from, as one commit holds them (#2851).
///
/// Never the checkout. A digest of an uncommitted file beside a commit that does not hold it
/// describes a state nobody can get back to, and the equality check the record exists for would
/// compare something the commit cannot answer. The steps do run against the checkout, so each
/// file read here is compared with it, and `start` says which differ.
struct AtCommit<'a> {
    root: &'a Path,
    commit: &'a str,
    /// The files read so far whose working-tree copy is not the commit's, in the order read.
    differs: Vec<String>,
}

impl<'a> AtCommit<'a> {
    fn new(root: &'a Path, commit: &'a str) -> Self {
        Self {
            root,
            commit,
            differs: Vec::new(),
        }
    }

    /// Say which files read so far differ in the working tree, where any does.
    ///
    /// On stderr, so that a reader of `--format json` is told too.
    fn note(&self, short: &str) {
        if !self.differs.is_empty() {
            crate::stderr::log_line!(
                "note: the working tree differs from {short} in {}. A phase records what that \
                 commit holds.",
                self.differs.join(", ")
            );
        }
    }

    /// The bytes of `rel` at the commit, or `None` where it holds no such file.
    ///
    /// Absence is asked of the tree, not read off a failure: a blob this clone lacks is an
    /// error, and recording it as absent would be a digest of the wrong thing.
    fn read(&mut self, rel: &str) -> Result<Option<Vec<u8>>> {
        let entry = crate::git::Git::new(self.root)
            .args(["ls-tree", self.commit])
            .paths([rel])
            .run()?;
        // `<mode> <type> <object>\t<path>`, or nothing.
        let mut fields = entry.split_whitespace();
        let linked = fields.next() == Some("120000");
        let committed = match fields.nth(1) {
            Some(_) if linked => self.link_target(rel)?,
            blob => blob.map(str::to_string),
        };
        let exists = self.root.join(rel).exists();
        let differs = match &committed {
            None => exists,
            // git compares a link by its name, so what the link reaches is hashed instead.
            Some(blob) if linked => {
                let on_disk = crate::git::Git::new(self.root)
                    .arg("hash-object")
                    .names([rel])
                    .try_run();
                on_disk.as_ref() != Some(blob)
            }
            // git's own answer rather than a comparison of bytes: a checkout with converted
            // line endings holds other bytes and the same file.
            Some(_) => !crate::git::Git::new(self.root)
                .args(["diff", "--quiet", "--no-ext-diff"])
                .rev(self.commit)
                .paths([rel])
                .succeeded(),
        };
        if differs {
            self.differs.push(rel.to_string());
        }
        let Some(blob) = committed else {
            return Ok(None);
        };
        let out = crate::git::Git::new(self.root)
            .args(["cat-file", "blob"])
            .rev(&blob)
            .output()?;
        if !out.status.success() {
            bail!(
                "reading {rel} at {}: {}",
                self.commit,
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        Ok(Some(out.stdout))
    }

    /// The blob the committed symlink `rel` reaches, or `None` where it leads to nothing the
    /// commit holds: a missing file, or one outside the repository.
    fn link_target(&self, rel: &str) -> Result<Option<String>> {
        let said = crate::git::Git::new(self.root)
            .args(["cat-file", "--batch-check", "--follow-symlinks"])
            .stdin(format!("{}:./{rel}\n", self.commit))
            .run()?;
        // `<object> blob <size>`; anything else is a word for why the link led nowhere.
        Ok(match crate::git::object_header(&said) {
            Some((object, "blob", _)) => Some(object.to_string()),
            _ => None,
        })
    }

    /// The digest of `rel`, or of nothing where the commit holds none.
    ///
    /// `cmd/run`'s form for the same two files: a corpus with no `.yidam/config.toml` has a
    /// real input state rather than an unknown one, and the digest of the empty string says so
    /// without a second representation for absence.
    fn digest(&mut self, rel: &str) -> Result<String> {
        Ok(sha256(&self.read(rel)?.unwrap_or_default()))
    }

    /// [`held_kuten`], at the commit.
    fn kuten(&mut self) -> Result<Held> {
        let Some(decl) = self.text(crate::kuten::DECISION_PATH)? else {
            return Ok(Held::default());
        };
        let decl = crate::kuten::parse_declaration(&decl, &crate::kuten::DECISION_PATH)?;
        let rel = format!("{}/{}/kuten.yml", crate::kuten::VENDORED_DIR, decl.name);
        let pin = crate::newer::PinAt::Commit(self.root.to_path_buf(), self.commit.to_string());
        let profile = match self.text(&rel)? {
            Some(text) => Some(crate::kuten::parse_profile(&text, &rel, &pin)?),
            None => None,
        };
        Ok(Held::of(decl, profile.as_ref()))
    }

    fn text(&mut self, rel: &str) -> Result<Option<String>> {
        self.read(rel)?
            .map(String::from_utf8)
            .transpose()
            .with_context(|| format!("{rel} is not UTF-8 at {}", self.commit))
    }
}

/// Land the record as one commit on `branch`, and move the ref.
///
/// `expected` is the sha the ref is believed to stand at, or `None` where this call creates
/// it. `update-ref <ref> <new> <old>` is a compare-and-swap, and the all-zero sha is git's
/// spelling of *must not exist* — the same guarantee in the one case where there is no old
/// value to name. `cmd/run` makes the argument for it; a phase run is a longer interval than
/// a calculator's and wants it more.
///
/// A failure under a git directory this process cannot write is reported as that, first: git
/// names the lock file or object it could not make, which a reader cannot act on (#2563).
fn land(
    root: &Path,
    branch: &str,
    parent: &str,
    expected: Option<&str>,
    rec: &Record,
    message: &str,
) -> Result<String> {
    write_record(root, branch, parent, expected, rec, message)
        .map_err(|e| explain_blocked(root, e, &format!("{branch} was not written")))
}

/// `e`, led by the blocked git directory where that is what stopped the write, and by `left`:
/// what the block left undone.
fn explain_blocked(root: &Path, e: anyhow::Error, left: &str) -> anyhow::Error {
    match crate::worktree::write_blocked(root) {
        Some(why) => e.context(format!("{why}\n  {left}")),
        None => e,
    }
}

/// [`land`], with git's own error for whatever stopped it.
fn write_record(
    root: &Path,
    branch: &str,
    parent: &str,
    expected: Option<&str>,
    rec: &Record,
    message: &str,
) -> Result<String> {
    let scratch = TempIndex::new(root, "phase")?;
    let index = scratch.path().to_path_buf();
    git(root, Some(&index), &["read-tree", parent], None)?;

    let path = record::path(&rec.phase);
    let blob = git(
        root,
        Some(&index),
        &["hash-object", "-w", "--stdin"],
        Some(&rec.to_yaml()?),
    )?;
    git(
        root,
        Some(&index),
        &[
            "update-index",
            "--add",
            "--cacheinfo",
            &format!("100644,{blob},{path}"),
        ],
        None,
    )?;
    let tree = git(root, Some(&index), &["write-tree"], None)?;
    let sha = commit_tree(root, &tree, parent, message, who().pair())?;
    match swap_branch(root, branch, &sha, expected)? {
        Swap::Moved => Ok(sha),
        Swap::Lost { .. } => {
            bail!("{branch} moved while the phase record was being written; nothing was landed")
        }
    }
}

// ── run ───────────────────────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize)]
struct PhaseRunReport {
    phase: String,
    r#type: String,
    branch: String,
    dry_run: bool,
    /// The plan as resolved, in the order it was resolved.
    plan: Vec<String>,
    /// Steps this invocation recorded — never the ones an earlier one already had.
    completed: Vec<Step>,
    /// Steps of the plan this phase has not got through.
    ///
    /// **Non-empty only under `--dry-run`.** A run that produces this report has completed
    /// its plan; a step that failed stops the command with an error rather than a report, and
    /// that error is where the outstanding count is said. The field is still emitted on a
    /// completed run — as `[]` — because a consumer must not have to tell "none outstanding"
    /// from "this binary does not report it".
    remaining: Vec<String>,
    /// Steps a previous invocation had already recorded, which this one did not re-enter the
    /// plan at. The number that makes resumption visible rather than merely true.
    ///
    /// Not a promise that none of them ran. A skipped step is still re-invoked when a later
    /// step declares itself `after` it and its own input state has moved — `after` doing its
    /// job — and when that happens it appears in `completed` beside the steps this invocation
    /// planned. The two fields together say what happened; either alone would round it.
    resumed: usize,
    /// Steps the manifest declares that this phase leaves out of its plan, each with the
    /// sentence that left it out: a step this binary does not invoke, or one that runs `after`
    /// such a step and so could never be handed its inputs.
    ///
    /// In the report and never in the record. The record's plan is what `interrupted` is
    /// judged against, and a step in it that nothing can run is a phase that can never leave
    /// `interrupted` (#1463). Always emitted, as `[]` where nothing was refused, for the reason
    /// `remaining` is.
    refused: Vec<Refused>,
    /// The paths the commits this invocation landed changed — what is now behind HEAD in the
    /// checkout. Text only: it is the argument to the `git restore` line the summary prints.
    #[serde(skip)]
    landed: Vec<String>,
    /// `{recorded, held}` where the kuten moved under this phase — RFC-0028 §2's
    /// annotate-never-silently-proceed, applied to a phase in flight across a re-vendor.
    #[serde(skip_serializing_if = "Option::is_none")]
    revision_skew: Option<Skew>,
}

/// A declared step the phase plan leaves out, and why.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
struct Refused {
    step: String,
    because: String,
}

/// Split a resolved plan into the steps this binary can invoke and the ones it cannot.
///
/// `cmd/run`'s pre-pass refuses a whole plan holding one unrunnable step, and that is right for
/// `yidam run`, which can be pointed at a step. `phase run` cannot: it takes the whole manifest,
/// so refusing the plan would mean a repository that declares one connector could never run a
/// phase at all. And handing `run` the steps one at a time without this split commits a plan
/// that stops at the first refused step and reads `interrupted` for good (#1463).
///
/// A step waiting `after` a refused one is refused with it. Its inputs are the refused step's
/// outputs, and `plan_and_write` would refuse it anyway — it resolves the step's `after`
/// closure and finds the same unrunnable declaration there. One pass is enough because the
/// plan is dependencies-first.
fn partition_plan(m: &Manifest, plan: &[&str]) -> Result<(Vec<String>, Vec<Refused>)> {
    let mut runnable = Vec::new();
    let mut refused: Vec<Refused> = Vec::new();
    for &step in plan {
        let cap = m.get(step)?;
        let because = match cap.unrunnable_because() {
            Some(why) => Some(format!(
                "declares {}, which this binary does not invoke. {}",
                why.declared, why.because
            )),
            None => cap
                .after
                .iter()
                .find(|dep| refused.iter().any(|r| &r.step == *dep))
                .map(|dep| format!("runs after `{dep}`, which this phase cannot run")),
        };
        match because {
            Some(because) => refused.push(Refused {
                step: step.to_string(),
                because,
            }),
            None => runnable.push(step.to_string()),
        }
    }
    Ok((runnable, refused))
}

/// The paths the commits between `from` and HEAD changed, which the checkout does not hold.
fn landed_since(root: &Path, from: &str) -> Vec<String> {
    listed(root, &["diff", "--name-only", from, "HEAD", "--"]).unwrap_or_default()
}

#[derive(Debug, serde::Serialize)]
struct Skew {
    recorded: Option<u32>,
    held: Option<u32>,
}

fn run_phase(dry_run: bool, format: Format) -> Result<()> {
    let root = crate::paths::working_corpus()?;
    require_yidam_repo(&root)?;
    crate::projection::refuse_if_projection(&root, "phase run")?;
    let (branch, slug, mut rec) = current_phase(&root)?;

    let manifest = Manifest::load(&root)?;
    let resolved = manifest.plan(None)?;
    if resolved.is_empty() {
        bail!("{MANIFEST} declares no capabilities, so this phase has nothing to run");
    }
    // Before anything is written, so a plan nothing can run lands no commit (#1463).
    let (plan, refused) = partition_plan(&manifest, &resolved)?;
    if plan.is_empty() {
        bail!(
            "no step {MANIFEST} declares can run here, so this phase has nothing to run and \
             nothing was written.\n{}",
            refused
                .iter()
                .map(|r| format!("  {} — {}", r.step, r.because))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
    let (started_at, _) = head(&root)?;

    let held = held_kuten(&root)?;
    let skew = rec
        .revision_skew(held.revision)
        .map(|(recorded, held)| Skew { recorded, held });

    let resumed = plan.iter().filter(|s| rec.is_completed(s)).count();
    let outstanding: Vec<String> = plan
        .iter()
        .filter(|s| !rec.is_completed(s))
        .cloned()
        .collect();

    if dry_run {
        let report = PhaseRunReport {
            phase: slug,
            r#type: rec.r#type.clone(),
            branch,
            dry_run: true,
            plan,
            completed: Vec::new(),
            remaining: outstanding,
            resumed,
            refused,
            landed: Vec::new(),
            revision_skew: skew,
        };
        return crate::report::finish(&root, format, report, |r| println!("{}", render_run(r)));
    }

    // Before the plan is recorded, so a run that would stop here lands no commit. A phase that has
    // got through this plan writes nothing, so it goes on.
    let replanned = rec.plan.as_deref() != Some(plan.as_slice());
    if replanned || !outstanding.is_empty() {
        record::refuse_unknown_keys(&root, "HEAD", &slug)?;
    }
    // For the same reason (#3281).
    if !outstanding.is_empty() {
        let names: Vec<&str> = plan.iter().map(String::as_str).collect();
        crate::cmd::run::refuse_later_receipts(&root, &manifest, &names)?;
    }

    // The plan is recorded before the first step is invoked, and that order is what makes an
    // interruption legible. A record that learned its plan on the way through could only ever
    // say "these steps ran" — never "and these did not", which is the whole of the difference
    // between `active` and `interrupted`.
    let mut recorded = Vec::new();
    if replanned {
        rec.plan = Some(plan.clone());
        commit_record(
            &root,
            &branch,
            &rec,
            &format!("scaffold: phase {slug} — a plan of {} step(s)", plan.len()),
            &format!(
                "The plan `yidam phase run` resolved, written before the first step is\n\
                 invoked so that a run interrupted partway says which steps did not happen.\n\n\
                 {}\n\nOperational: the pipeline advanced and no understanding changed.\n",
                plan.iter()
                    .map(|s| format!("  {s}"))
                    .collect::<Vec<_>>()
                    .join("\n")
            ),
        )?;
    }

    for step in &plan {
        if rec.is_completed(step) {
            continue;
        }
        // One step at a time, through the executor that already owns freshness, routing and
        // the commit. `plan_and_write` re-resolves this step's `after` closure on each call,
        // and every dependency it finds is already fresh — its receipt matches — so the
        // repeated resolution costs a comparison and lands nothing. The alternative, a
        // callback into the executor's loop, would put this module inside the one code path
        // whose invariant `run_route_claims.rs` exists to pin.
        let report =
            crate::cmd::run::plan_and_write(&root, Some(step), false).with_context(|| {
                // The step failed, and everything before it is already committed, so the repair
                // is to fix the step and re-run rather than to start over. Said here because
                // this is the one path that produces no report to say it.
                let left = plan.iter().filter(|s| !rec.is_completed(s)).count();
                let mut msg = format!(
                    "`{step}` did not complete, so the phase stops here with {} of {} step(s) \
                 recorded.\n  {branch} now reads `interrupted`. Fix the step and re-run \
                 `yidam phase run` — the {left} outstanding step(s) are what it will invoke, \
                 and nothing already recorded is re-entered.",
                    rec.completed.len(),
                    plan.len(),
                );
                msg.push_str(&restore_advice(&landed_since(&root, &started_at)));
                msg
            })?;
        for s in &report.steps {
            let done = Step {
                step: s.step.clone(),
                outcome: s.outcome.tag().to_string(),
                commit: s.committed.as_ref().map(|c| c.commit.clone()),
            };
            // Two things arrive here that look alike and are not. `plan_and_write` re-resolves
            // this step's `after` closure on every call, so its report names the upstreams
            // too — and an upstream is either **fresh**, in which case the executor skipped
            // it and this invocation learned nothing the record did not hold, or it was
            // re-invoked because its own input state moved, which is `after` doing its job.
            //
            // Only the second is written. Overwriting a recorded `ran` with a later
            // observation of `skipped` would drop the commit sha that entry exists to carry,
            // and reporting it would put a step nothing did into a list of what this run did.
            let known = rec.completed.iter_mut().find(|e| e.step == done.step);
            match (known, done.outcome.as_str()) {
                (Some(existing), "ran") => *existing = done.clone(),
                (Some(_), _) => continue,
                (None, _) => rec.completed.push(done.clone()),
            }
            match recorded
                .iter_mut()
                .find(|e: &&mut Step| e.step == done.step)
            {
                Some(existing) => *existing = done,
                None => recorded.push(done),
            }
        }
        commit_record(
            &root,
            &branch,
            &rec,
            &format!(
                "scaffold: phase {slug} — {step} recorded, {}/{} done",
                rec.completed.len(),
                plan.len()
            ),
            &format!(
                "`{step}` completed and the phase record says so, committed before the next\n\
                 step is invoked. A run killed here resumes at the step after this one.\n\n\
                 Operational: the pipeline advanced and no understanding changed.\n"
            ),
        )?;
    }

    let report = PhaseRunReport {
        phase: slug,
        r#type: rec.r#type.clone(),
        branch,
        dry_run: false,
        plan,
        completed: recorded,
        remaining: rec.remaining(),
        resumed,
        refused,
        landed: landed_since(&root, &started_at),
        revision_skew: skew,
    };
    crate::report::finish(&root, format, report, |r| println!("{}", render_run(r)))
}

/// Land the record as it now stands, unless it is already the committed bytes.
///
/// Returns without writing when the tree would not move, which is `cmd/run`'s rule and its
/// reason: the record carries no clock, so a re-run against an unchanged state produces
/// byte-identical bytes, and an empty commit per invocation would turn the log into a record
/// of how often somebody ran the command.
fn commit_record(
    root: &Path,
    branch: &str,
    rec: &Record,
    subject: &str,
    body: &str,
) -> Result<Option<String>> {
    let (parent, _) = head(root)?;
    let committed = git(
        root,
        None,
        &[
            "rev-parse",
            &format!("{parent}:{}", record::path(&rec.phase)),
        ],
        None,
    );
    let produced = git(
        root,
        None,
        &["hash-object", "--stdin"],
        Some(&rec.to_yaml()?),
    )?;
    if matches!(committed, Ok(ref c) if *c == produced) {
        return Ok(None);
    }
    let message = format!("{subject}\n\n{body}");
    land(root, branch, &parent, Some(&parent), rec, &message).map(Some)
}

/// What to say about a checkout the commits moved past, or nothing where none landed.
///
/// `commit_record` and the executor both move the ref and never the index — `cmd/run`'s rule,
/// and RFC-0026 §5's reason for it. So after a run the index reads as a staged revert of what
/// the run committed, which is easy to commit by accident (#1463). Said in the same words
/// `yidam run` closes with, scoped to the paths that moved so nobody's own edits are restored
/// over.
fn restore_advice(landed: &[String]) -> String {
    if landed.is_empty() {
        return String::new();
    }
    format!(
        "\n\nYour working tree and index were not touched, so they are now behind HEAD and \
         read as a\nstaged revert of what was committed. Do not commit that; take the commits \
         instead:\n\n    git restore --source=HEAD --worktree --staged -- {}",
        landed.join(" ")
    )
}

fn render_run(r: &PhaseRunReport) -> String {
    let mut out = format!("{} — {} phase", r.branch, r.r#type);
    if r.dry_run {
        out.push_str("  (dry run — nothing invoked, nothing written)");
    }
    out.push_str("\n\n");
    for step in &r.plan {
        let mark = match r.completed.iter().find(|s| &s.step == step) {
            Some(s) => format!("{:<9}", s.outcome),
            None if r.remaining.iter().any(|s| s == step) => "pending  ".to_string(),
            None => "recorded ".to_string(),
        };
        let _ = writeln!(out, "  {mark} {step}");
    }
    if r.resumed > 0 {
        let _ = writeln!(
            out,
            "\n{} step(s) were already recorded and were not re-invoked.",
            r.resumed
        );
    }
    // Only under `--dry-run`. A run that reaches its report has completed its plan: a step
    // that failed returned an error from the loop above, which is where the outstanding
    // count is reported instead. A branch here for the non-dry case would be one nobody
    // can take.
    if !r.remaining.is_empty() && r.dry_run {
        let _ = writeln!(
            out,
            "\n{} step(s) outstanding. The phase reads `interrupted` until they complete.",
            r.remaining.len()
        );
    }
    if !r.refused.is_empty() {
        let _ = writeln!(
            out,
            "\n{} declared step(s) are not in this phase's plan, because this binary cannot run \
             them:",
            r.refused.len()
        );
        for s in &r.refused {
            let _ = writeln!(out, "  {} — {}", s.step, s.because);
        }
    }
    let advice = restore_advice(&r.landed);
    if !r.dry_run && !advice.is_empty() {
        out.push_str(&advice);
        out.push('\n');
    }
    if let Some(s) = &r.revision_skew {
        let _ = writeln!(
            out,
            "\nThe kuten moved under this phase: opened at revision {}, this repository holds \
             {}.\n  The declared type was validated against the list as it stood then.",
            s.recorded.map_or("none".to_string(), |r| r.to_string()),
            s.held.map_or("none".to_string(), |r| r.to_string()),
        );
    }
    out
}

// ── settle ────────────────────────────────────────────────────────────────────

#[derive(Debug, serde::Serialize)]
struct SettleReport {
    phase: String,
    r#type: String,
    branch: String,
    /// The baseline this phase settles onto: `main`, `master` or an elector's `ma/<name>`.
    baseline: String,
    /// Commits unique to the branch. `PHASES.md`: *a phase that never produces commits is an
    /// open inquiry thread, not a settled phase.*
    commits: usize,
    /// Commits on the baseline that the phase lacks, from [`baseline_ahead`]. Where it is not 0 the
    /// merge combines two trees and nothing here has checked the result. A warning and never a
    /// refusal: `ready` does not read it (#3314).
    baseline_ahead: usize,
    /// Repository-relative paths the phase changed against the baseline, without its own record
    /// and without a file whose only change is a refreshed REGEN block: [`start`] writes the one
    /// and `settle` the other, so neither says that the phase did anything (#2852).
    outputs: Vec<String>,
    /// Steps the record says were invoked, which are work whether or not they changed a file.
    #[serde(skip)]
    ran: usize,
    /// Steps the phase's plan has not got through. A phase settled over these settles work
    /// that did not finish, which is why they are reported rather than assumed absent.
    remaining: Vec<String>,
    /// Whether this phase has produced what `PHASES.md` requires before a merge.
    ready: bool,
    /// Every reason it is not ready, in the order the text gives them. Empty when `ready` (#2897).
    not_ready: Vec<NotReady>,
    /// The files whose state here `--merge` refuses, whether or not the phase is ready (#2896).
    merge_refuses: Vec<MergeRefuses>,
    /// The `--no-ff` merge subject, checked against the closed vocabulary. **Drafted, never
    /// written** — see the module doc.
    subject: String,
    /// The REGEN blocks: refreshed and staged here, or why the phase cannot close over them.
    regen: RegenSettle,
    #[serde(skip_serializing_if = "Option::is_none")]
    revision_skew: Option<Skew>,
    /// Whether this phase built something the conventions do not lay out, and whether it told
    /// the template. A question and never a refusal: `ready` does not read it (#1469).
    upstream: UpstreamAsk,
    /// The other worktree the baseline is checked out in, where the merge has to be written.
    #[serde(skip)]
    baseline_at: Option<std::path::PathBuf>,
    /// What `--merge` wrote. Absent without `--merge`, where nothing is written.
    #[serde(skip_serializing_if = "Option::is_none")]
    merged: Option<Merged>,
}

/// One thing that stops a phase settling: a word a program can match, and the sentence for it.
#[derive(Debug, serde::Serialize)]
struct NotReady {
    reason: Reason,
    because: String,
}

/// Why a phase is not ready. The schema's `not_ready[].reason` names the same words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
enum Reason {
    /// The branch holds no commit its baseline lacks.
    NoCommits,
    /// No output, and no step that ran.
    NothingProduced,
    /// Steps of the recorded plan have not completed.
    StepsRemaining,
    /// A generator refused what it read, so no block could be compared.
    RegenFailed,
    /// A block counts files that no commit holds.
    BlocksReadUncommitted,
    /// A block is stale, here or on the commit, and the checkout differs from `HEAD`, so nothing
    /// was refreshed.
    BlocksStaleOverEdits,
    /// A block is still stale after the refresh.
    BlocksStaleAfterRefresh,
    /// A block names a command no generator writes.
    BlocksUnclaimed,
    /// The commit could not be checked out, so its blocks were not compared.
    BlocksNotChecked,
}

/// Every reason the phase described is not ready, or none.
///
/// `ready` is this list being empty, so the flag and the reasons cannot disagree.
fn not_ready(
    commits: usize,
    worked: bool,
    baseline: &str,
    remaining: &[String],
    regen: &RegenSettle,
) -> Vec<NotReady> {
    let mut why = Vec::new();
    let mut say = |reason, because| why.push(NotReady { reason, because });
    if let Some(failed) = &regen.failed {
        say(Reason::RegenFailed, failed.clone());
    }
    if let Some(why) = &regen.unchecked {
        let why = why.split_whitespace().collect::<Vec<_>>().join(" ");
        say(
            Reason::BlocksNotChecked,
            format!("the REGEN blocks of the commit were not checked: {why}"),
        );
    }
    let stale = regen.stale.len();
    if stale > 0 {
        let (reason, because) = if regen.untracked {
            (
                Reason::BlocksReadUncommitted,
                match regen.dirty.is_empty() {
                    true => format!(
                        "{stale} REGEN block(s) say what a checkout of the commit alone does not"
                    ),
                    false => format!(
                        "{stale} REGEN block(s) depend on file(s) that are not committed: {}",
                        regen.dirty.join(", ")
                    ),
                },
            )
        } else if !regen.absent.is_empty() {
            (
                Reason::BlocksStaleOverEdits,
                format!(
                    "{stale} REGEN block(s) are stale on the commit at HEAD, and this checkout does \
                     not hold: {}",
                    regen.dirty.join(", ")
                ),
            )
        } else if !regen.dirty.is_empty() {
            (
                Reason::BlocksStaleOverEdits,
                format!(
                    "{stale} REGEN block(s) are stale, here or on the commit at HEAD, and the \
                     checkout differs from HEAD in: {}",
                    regen.dirty.join(", ")
                ),
            )
        } else {
            (
                Reason::BlocksStaleAfterRefresh,
                format!("{stale} REGEN block(s) are still stale after a refresh"),
            )
        };
        say(reason, because);
    }
    if !regen.unclaimed.is_empty() {
        let n = regen.unclaimed.len();
        say(
            Reason::BlocksUnclaimed,
            format!("{n} REGEN block(s) name a command no generator writes"),
        );
    }
    if !worked {
        say(
            Reason::NothingProduced,
            "the phase changed no file of its own, and no step of it ran".to_string(),
        );
    }
    if commits == 0 {
        say(
            Reason::NoCommits,
            format!("the branch has no commit that {baseline} lacks"),
        );
    }
    if !remaining.is_empty() {
        say(
            Reason::StepsRemaining,
            format!(
                "{} step(s) of the plan never completed: {}",
                remaining.len(),
                remaining.join(", ")
            ),
        );
    }
    why
}

/// A file `--merge` refuses over: a word a program can match, and the sentence for it.
#[derive(Debug, serde::Serialize)]
struct MergeRefuses {
    file: String,
    reason: Differs,
    because: &'static str,
}

/// How a file here is neither the commit's nor a refresh. The schema's `merge_refuses[].reason`
/// names the same words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
enum Differs {
    /// Staged, with a difference outside every REGEN block, or none to compare with.
    StagedChange,
    /// Staged, and it differs only inside its REGEN blocks, not as a refresh of the commit would.
    StagedBlock,
    /// Edited and not staged.
    UnstagedChange,
}

impl Differs {
    fn because(self) -> &'static str {
        match self {
            Self::StagedChange => "staged, and not what `yidam regen` writes from the commit",
            Self::StagedBlock => {
                "staged with a REGEN block that is not what `yidam regen` writes from the commit. \
                 The block was edited, or it reads a file the commit does not hold"
            }
            Self::UnstagedChange => "changed here and not staged",
        }
    }

    fn at(self, file: String) -> MergeRefuses {
        MergeRefuses {
            file,
            reason: self,
            because: self.because(),
        }
    }
}

/// The question `settle` asks at the end of a phase: did it build around a yidam gap? (#1469)
///
/// `guidelines/upstream.md` says *a misfit that is worth a workaround is worth an issue*, and
/// one corpus carried four workarounds across ~4,500 commits without filing one: a pinned
/// `corpora.toml`, copied packs, 65 mirrored ontology files, a hand-made question outbox. The
/// norm was read at session start and asked at no point a workaround got written. The end of
/// a phase is such a point, and this is where the question is asked.
///
/// **What it reads is structural, not prose.** A file the phase *added* outside every
/// directory `directories.md` lays out — [`crate::upstream::LAID_OUT`] — is a directory the
/// conventions did not anticipate, which is the shape all four took. Over the 743 phase merges
/// on hand on 2026-11-11 that fired on 19, among them a 121-file `mirror/`; counting `crates/`,
/// `packages/` and `web/` as well would have fired on every other phase of a working corpus.
/// What it cannot see is a workaround inside a laid-out directory — a mirrored `.ont.yml`
/// under `.yidam/corpus/` — or one that adds no file at all.
///
/// **And it never files.** A phase whose commits already cite the template's tracker is asked
/// nothing; otherwise the body is drafted for a person to edit and send, with the pin and the
/// paths filled in and the part only they know — what it cost — left for them.
#[derive(Debug, serde::Serialize)]
struct UpstreamAsk {
    /// The template's `owner/repo`, from `.yidam.toml`'s `origin`.
    repository: String,
    /// Files this phase added outside every directory `directories.md` lays out.
    unlaid: Vec<String>,
    /// Upstream issues this phase's commits cite.
    cited: Vec<u64>,
    /// The `from:derived-repo` body, drafted when `unlaid` is non-empty and `cited` is empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    draft: Option<String>,
}

impl UpstreamAsk {
    fn read(root: &Path, phase: &str, branch: &str, baseline: &str) -> Self {
        use crate::upstream;
        let repository = upstream::template_slug(root);
        let range = format!("{baseline}...{branch}");
        let unlaid: Vec<String> = listed(root, &["diff", "--name-only", "--diff-filter=A", &range])
            .unwrap_or_default()
            .into_iter()
            .filter(|p| upstream::is_unlaid(p))
            .collect();
        let not_base = format!("^{baseline}");
        let cited = upstream::citations(root, &[branch, &not_base], &repository).issues;
        let draft = (!unlaid.is_empty() && cited.is_empty()).then(|| {
            upstream::draft(
                &repository,
                upstream::template_pin(root).as_deref(),
                phase,
                &unlaid,
            )
        });
        Self {
            repository,
            unlaid,
            cited,
            draft,
        }
    }
}

/// The upstream question, for the text report. Empty when there is nothing to ask.
fn render_upstream(u: &UpstreamAsk) -> String {
    let Some(draft) = &u.draft else {
        return String::new();
    };
    let mut out = String::new();
    let _ = write!(
        out,
        "\nThis phase added {} file(s) outside every directory directories.md lays out:\n",
        u.unlaid.len()
    );
    for (dir, n) in crate::upstream::group(&u.unlaid) {
        let _ = writeln!(out, "  {dir}  ({n})");
    }
    let _ = write!(
        out,
        "\nIf any of that works around a gap in yidam, it is worth an issue (upstream.md). No\n\
         commit in this phase cites {}. A draft, for you to edit and send — nothing was filed:\n\n  \
         gh issue create --repo {} --label \"{}\" --title \"…\" --body-file <draft>\n\n",
        u.repository,
        u.repository,
        crate::upstream::LABEL
    );
    for line in draft.lines() {
        let _ = writeln!(out, "    {line}");
    }
    out.push_str(
        "\nIf it is domain tooling, record the directory in AGENTS.md and .yidam/decisions/\n\
         (directories.md, \"A directory these conventions do not name\"); this asks nothing more.\n",
    );
    out
}

/// What `settle --merge` wrote, in the order it wrote it.
#[derive(Debug, serde::Serialize)]
struct Merged {
    /// Always null. The merge carries the blocks `settle` refreshed (RFC-0054 §2.1), so no
    /// `regen:` commit is written before it; the field stays so a reader of the JSON that
    /// asked for it is not broken.
    regen: Option<String>,
    /// The `--no-ff` merge commit now at the tip of the baseline.
    merge: String,
    /// The subject the merge carries — the draft, or the draft with `--summary` in place of
    /// the tally.
    subject: String,
    /// Whether the checkout was moved to the baseline. False when git refused the switch, in
    /// which case the merge stands and the switch is printed for a person.
    switched: bool,
    /// Whether the phase branch was deleted. Only after a switch: git refuses to delete the
    /// branch that is checked out.
    deleted: bool,
}

/// What `settle` did about the REGEN blocks, and what it could not.
///
/// The shape `regen --check` reports, plus the two facts only this step has: which files it
/// staged, and whether it declined to refresh because the checkout is not the commit.
#[derive(Debug, serde::Serialize)]
struct RegenSettle {
    /// Every block current and claimed, after whatever this step refreshed. `ready` requires
    /// it: a phase settled over a stale block fails its first build.
    passed: bool,
    /// Blocks still stale. Empty when `passed`. Non-empty with `dirty` empty means a refresh
    /// ran and did not clear them — a generator reading something outside the tree.
    stale: Vec<crate::regen::Stale>,
    /// Blocks no generator writes, which no refresh can clear. Empty when `passed`.
    unclaimed: Vec<crate::regen::Unclaimed>,
    /// Files holding REGEN blocks whose refresh is staged and not yet committed — by this
    /// run, or by an earlier one whose printed sequence has not been run yet. The `regen:`
    /// commit the sequence opens with is exactly these, and it is printed while they wait:
    /// a second `settle` that found nothing stale and said nothing about the index would
    /// hand back a merge the index refuses.
    staged: Vec<String>,
    /// Tracked files whose working-tree content differs from `HEAD`, when a stale block was
    /// found over them, or untracked ones that change what `regen` writes. Nothing was
    /// refreshed: see the module doc.
    dirty: Vec<String>,
    /// What a generator said when it refused what it read, so that no block could be compared.
    /// `stale`, `staged` and `dirty` are then empty because nothing answered them.
    #[serde(skip_serializing_if = "Option::is_none")]
    failed: Option<String>,
    /// Whether `dirty` holds untracked files, which `git reset` does not sync.
    #[serde(skip)]
    untracked: bool,
    /// Whether `dirty` holds files whose change git was told not to show.
    #[serde(skip)]
    hidden: bool,
    /// Where not empty, `dirty` is these: the files of stale blocks that this checkout does not
    /// hold, so a refresh of them could not be written here.
    #[serde(skip)]
    absent: Vec<Absent>,
    /// Why the commit's blocks were not compared. `not_ready` carries it.
    #[serde(skip)]
    unchecked: Option<String>,
}

/// A file that a refresh changes and that is not here to be refreshed (#2919).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Absent {
    file: String,
    /// `HEAD` holds it, so it was left out here: by a sparse checkout, or by hand under a
    /// `skip-worktree` flag. `false` for one that the refresh would add.
    left_out: bool,
    /// What is in its place: its own path, or that of a folder it is in.
    occupied: Option<String>,
}

/// The remote-tracking ref that holds branch `name`, as `<remote>/<name>`, where one does.
fn remote_copy(root: &Path, name: &str) -> Option<String> {
    let args = [
        "for-each-ref",
        "--format=%(refname:lstrip=2)",
        "refs/remotes",
    ];
    let remotes = crate::git::remotes(root);
    let refs = git(root, None, &args, None).ok()?;
    refs.lines()
        .find(|tracking| crate::git::tracked_branch(tracking, &remotes) == Some(name))
        .map(str::to_string)
}

/// The branch this phase settles onto: the one its record names (#2840).
///
/// `named` is `--baseline`, for a record that cannot say. That is one an older binary wrote, or
/// one whose branch is gone. A record that names a branch still here outranks it, because a
/// phase settled elsewhere carries the rest of its own baseline there with it, unresolved.
///
/// A record naming none, in a repository with no `ma/*` branch, can only mean `main`.
fn settles_onto(root: &Path, rec: &Record, named: Option<&str>) -> Result<String> {
    let recorded = rec.input.baseline.as_deref();
    let here = |name: &str| branch_tip(root, name).is_some();
    if let Some(recorded) = recorded.filter(|b| !here(b)) {
        if let Some(remote) = remote_copy(root, recorded) {
            bail!(
                "this phase was opened from {recorded}, and this clone holds it only as {remote}.\n  \
                 Make the branch here, then settle again:\n\n    git branch {recorded} {remote}\n\n  \
                 If {recorded} was renamed or deleted, drop the old name, then name the baseline \
                 with `--baseline`:\n\n    git branch -d -r {remote}"
            );
        }
    }
    if let Some(named) = named {
        // Any recorded baseline is outranked only once its branch is gone.
        if let Some(recorded) = recorded.filter(|b| *b != named && here(b)) {
            bail!(
                "this phase was opened from {recorded}, so it settles onto {recorded} and not \
                 onto {named}.\n  \
                 `--baseline` is for a phase whose record names no baseline, or one that is gone."
            );
        }
        if !is_baseline(root, named)? {
            bail!(
                "`{named}` is not a baseline — PHASES.md settles a phase onto `main`, or onto \
                 the elector's `ma/<name>` position."
            );
        }
        if !here(named) {
            bail!("there is no local branch `{named}` to settle this phase onto.");
        }
        return Ok(named.to_string());
    }
    // Read as no position, a phase opened from an elector's branch settles onto `main`.
    let positions: Vec<crate::git::PhaseRef> = crate::git::read_phase_refs(root)
        .context("git could not be asked which `ma/*` branches there are")?
        .into_iter()
        .filter(|r| r.kind == crate::git::RefKind::Position)
        .collect();
    if let Some(recorded) = recorded.filter(|b| is_position(b)) {
        if here(recorded) {
            return Ok(recorded.to_string());
        }
        bail!(
            "this phase was opened from {recorded}, and there is no such branch now.\n  \
             If it was renamed, name it: `yidam phase settle --baseline <branch>`. \
             `git branch --list main 'ma/*'` lists the baselines here."
        );
    }
    let base = crate::git::read_base_branch(root)?;
    if rec.input.baseline.is_none() && !positions.is_empty() {
        let names: Vec<&str> = base
            .iter()
            .map(String::as_str)
            .chain(positions.iter().map(|r| r.name.as_str()))
            .collect();
        bail!(
            "this phase's record does not say which baseline it was opened from, and this \
             repository has more than one: {}.\n  \
             An older yidam opened it, or it was opened from a branch that is not a baseline. \
             Name the one it settles onto:\n\n    yidam phase settle --baseline <branch>",
            names.join(", ")
        );
    }
    base.context(
        "no `main` or `master` to settle onto — PHASES.md settles a phase onto the baseline",
    )
}

/// `settle`, and with `merge` (the `--summary`, if any) the merge written.
fn settle(named: Option<&str>, merge: Option<Option<String>>, format: Format) -> Result<()> {
    let root = crate::paths::working_corpus()?;
    require_yidam_repo(&root)?;
    crate::projection::refuse_if_projection(&root, "phase settle")?;
    let (branch, slug, rec) = current_phase(&root)?;

    let baseline = settles_onto(&root, &rec, named)?;

    let not_base = format!("^{baseline}");
    let commits = git(
        &root,
        None,
        &["rev-list", "--count", &branch, &not_base],
        None,
    )
    .ok()
    .and_then(|s| s.trim().parse::<usize>().ok())
    .unwrap_or(0);
    let tip = branch_tip(&root, &baseline).unwrap_or_else(|| baseline.clone());
    let baseline_ahead = baseline_ahead(&root, &tip)?;
    let outputs = outputs(&root, &baseline, &branch, &slug)?;

    let regen = settle_regen(&root)?;
    // By hand, the merge carries the `regen:` commit the sequence opens with, so the tally
    // counts it — the draft describes the merge a person is about to write, not the branch as
    // it stood before this step staged anything. `--merge` writes the refresh into the merge
    // itself (RFC-0054 §2.1), so there is no such commit to count. The refreshed files are in
    // `regen.staged` and not in the outputs, either way.
    let commits = commits + usize::from(merge.is_none() && !regen.staged.is_empty());

    let remaining = rec.remaining();
    // A step that was invoked is work the phase did, although it reproduced the committed bytes
    // or landed its result on a `propose/*` branch, and the record is where that is held. A
    // skipped one was not invoked: its result stood before the phase opened.
    let ran = rec.completed.iter().filter(|s| s.outcome == "ran").count();
    let worked = !outputs.is_empty() || ran > 0;
    let not_ready = not_ready(commits, worked, &baseline, &remaining, &regen);
    let ready = not_ready.is_empty();
    let mut merge_refuses = merge_refuses(&root, &regen.staged)?;
    // Nothing was compared, so an earlier refresh is not told from an edit (#2919).
    let untold = match (&regen.failed, &regen.unchecked) {
        (Some(_), _) => Some(
            "staged with a changed REGEN block, and `yidam regen` fails, so whether it is a \
             refresh cannot be told",
        ),
        (_, Some(_)) => Some(
            "staged with a changed REGEN block, and the commit was not checked, so whether it is \
             a refresh cannot be told",
        ),
        _ => None,
    };
    for f in &mut merge_refuses {
        if let (Differs::StagedBlock, Some(because)) = (f.reason, untold) {
            f.because = because;
        }
    }
    let subject = merge_subject(&slug, commits, outputs.len(), ran);
    // The subject this drafts carries `phase`, which GRAPH.md closes and `lint --commits`
    // reads. Checked here rather than assumed, because a drafted subject a person pastes is
    // one this tool is answerable for — the same reason `cmd/run` builds its subject from a
    // verb the manifest already validated.
    debug_assert!(
        yidam_core::git::is_recognized_verb(
            subject
                .split_once(": ")
                .map_or(subject.as_str(), |(v, _)| v)
        ),
        "the drafted merge subject is outside the closed vocabulary: {subject}"
    );

    let held = held_kuten(&root)?;
    let upstream = UpstreamAsk::read(&root, &slug, &branch, &baseline);
    let mut report = SettleReport {
        baseline_at: crate::worktree::holding(&root, &baseline),
        phase: slug,
        r#type: rec.r#type.clone(),
        branch,
        baseline,
        commits,
        baseline_ahead,
        outputs,
        ran,
        remaining,
        ready,
        not_ready,
        merge_refuses,
        subject,
        regen,
        revision_skew: rec
            .revision_skew(held.revision)
            .map(|(recorded, held)| Skew { recorded, held }),
        upstream,
        merged: None,
    };
    if let Some(summary) = merge {
        if !report.ready {
            let mut why = render_settle(&report);
            why.push_str("\nNothing was merged: `--merge` writes only a phase that is ready.");
            return Err(crate::report::GateFailed::saying(why).into());
        }
        report.merged = Some(write_merge(&root, &report, summary.as_deref())?);
    }
    crate::report::finish(&root, format, report, |r| println!("{}", render_settle(r)))
}

/// How many commits `baseline` has that HEAD lacks: 0 exactly where it is an ancestor of HEAD.
///
/// [`settle`] warns where it is not 0 and [`write_merge`] refuses there. Both ask here, so the two
/// cannot disagree. Ancestry is asked first and on its own, because a count over commits whose
/// dates are out of order can include one that HEAD does hold.
fn baseline_ahead(root: &Path, baseline: &str) -> Result<usize> {
    let ancestor = crate::git::Git::new(root)
        .args(["merge-base", "--is-ancestor"])
        .rev(baseline)
        .rev("HEAD")
        .succeeded();
    if ancestor {
        return Ok(0);
    }
    let count = crate::git::Git::new(root)
        .args(["rev-list", "--count"])
        .revs([baseline, "^HEAD"])
        .run()?;
    count
        .parse()
        .with_context(|| format!("git counted `{count}` commits on {baseline}"))
}

/// What a baseline that has moved on means for the merge, as `settle` and its `--merge` say it.
fn moved_on(r: &SettleReport) -> String {
    format!(
        "{} has moved on since {} branched from it, so this merge would combine two trees \
         rather than record one",
        r.baseline, r.branch
    )
}

/// How to bring the baseline in, up to the full stop. git merges nothing over a staged change, and
/// `settle` may have staged a refresh.
fn catch_up(r: &SettleReport) -> String {
    let staged = match r.regen.staged.is_empty() {
        true => "",
        false => {
            "Commit the refreshed blocks, because git merges nothing over a staged change.\n  "
        }
    };
    format!(
        "{staged}Bring the baseline into the phase first (`git merge {}` on {})",
        r.baseline, r.branch
    )
}

/// The paths `branch` changed since `baseline` that are the phase's own (#2852).
///
/// Not its record, which `start` commits before anything has happened. Not a file that differs
/// only inside its REGEN blocks, or a native skill entry `regen` wrote, because those follow from
/// the tree and `settle` refreshes them itself. That is asked of the content, not of who
/// committed it: by hand the refresh is a commit on the phase branch, and so is `regen --commit`.
fn outputs(root: &Path, baseline: &str, branch: &str, slug: &str) -> Result<Vec<String>> {
    let record = record::path(slug);
    let range = format!("{baseline}...{branch}");
    let moved = moved_from(root, &range);
    // Read as nothing, a phase that produced something is one with nothing to settle.
    let changed: Vec<String> = listed(root, &["diff", "--name-only", "--no-renames", &range])
        .context("git could not be asked what this phase changed")?
        .into_iter()
        .filter(|p| *p != record)
        .collect();
    let base = git(root, None, &["merge-base", baseline, branch], None)?;
    let specs: Vec<String> = changed
        .iter()
        .filter(|p| crate::regen::reads_regen(p))
        .flat_map(|p| [format!("{base}:{p}"), format!("{branch}:{p}")])
        .collect();
    let blobs = crate::cmd::lint::history::files_at(root, &specs)?;
    let own: Vec<String> = changed
        .into_iter()
        .filter(|p| {
            let before = blobs.get(&format!("{base}:{p}"));
            let after = blobs.get(&format!("{branch}:{p}"));
            let generated = |text: &String| crate::cmd::native_skills::wrote(p, text);
            let derived = match (before, after) {
                (Some(before), Some(after)) => {
                    let outside = |text| crate::regen::outside_blocks(p, text);
                    generated(before) && generated(after) || outside(before) == outside(after)
                }
                (Some(one), None) | (None, Some(one)) => generated(one),
                (None, None) => false,
            };
            !derived
        })
        .collect();
    // A moved file is one output, at its new path. Only where that path is one: a file deleted
    // as `regen` wrote one like it is a deletion, and it is listed.
    Ok(own
        .iter()
        .filter(|p| !moved.get(*p).is_some_and(|to| own.contains(to)))
        .cloned()
        .collect())
}

/// The files `range` moved, from the old path to the new.
fn moved_from(root: &Path, range: &str) -> HashMap<String, String> {
    let args = ["diff", "--name-status", "-z", "--find-renames"];
    let listing = git(
        root,
        None,
        &[&args[..], &["--diff-filter=R", range]].concat(),
        None,
    );
    // `R<score>`, the old path and the new, each ended by a NUL.
    let listing = listing.unwrap_or_default();
    let fields: Vec<&str> = listing.split('\0').collect();
    fields
        .chunks_exact(3)
        .map(|f| (f[1].to_string(), f[2].to_string()))
        .collect()
}

/// `settle --merge`: write the merge `render_settle` would otherwise print (#1452).
///
/// # What licenses a tool to write a `phase:` merge
///
/// The owner's decision on #1438, recorded in PHASES.md and checked there against Article V:
/// `phase settle` may write the merge of a phase ref, under this module's author — phase refs
/// only, never `propose/*`, never `rigpa/*`, and nothing else merges itself. Article V binds
/// a resolution to what the participating positions hold, *synthesis, not generation*, and a
/// tool-written merge keeps to it only where it introduces nothing but what `regen` derives
/// from the tip (RFC-0054 §2.1) — a REGEN block is a function of the tree and its history, so
/// deriving it decides nothing. So every refusal below is a case where the merge would have to
/// introduce something else:
///
/// - **The baseline must be an ancestor of the phase.** Then the merge's tree is the phase
///   tip's tree, byte for byte, but for the blocks `settle` refreshed — the tree this command
///   just checked — and there is nothing to resolve. A baseline that moved on is refused rather than merged: bringing it into the
///   phase is a merge with conflicts a person may have to decide, and a git-generated one.
/// - **The checkout must be the commit**, but for the REGEN blocks `settle` staged. Anything
///   else staged or edited is somebody's work, and the switch at the end would carry it. A
///   staged file is one of those blocks only where it is what `regen` writes from the tip, byte
///   for byte: text beside a block, in the same file, is somebody's work too (#2843).
/// - **The baseline must not be checked out in another worktree.** Moving its ref would leave
///   that checkout looking as if somebody had reverted the phase.
///
/// The baseline moves by compare-and-swap, so a baseline that moved while this ran is a
/// refusal, not a lost commit. The author is `yidam phase`; the committer is whoever ran it.
fn write_merge(root: &Path, r: &SettleReport, summary: Option<&str>) -> Result<Merged> {
    let subject = match summary.map(str::trim) {
        None => r.subject.clone(),
        Some("") => bail!("`--summary` is empty — say what the phase produced, or omit it"),
        Some(text) if text.contains('\n') => {
            bail!("`--summary` is one line: it replaces the tally in the merge's subject")
        }
        Some(text) => format!("phase: {} — {text}", r.phase),
    };

    // The checkout is the commit, but for the blocks `settle` staged. Asked again rather than
    // read off the report, because the index is what is written below.
    let foreign: Vec<String> = merge_refuses(root, &r.regen.staged)?
        .into_iter()
        .map(|f| f.file)
        .collect();
    if !foreign.is_empty() {
        // A block refreshed by hand over an untracked node differs too, and committing it would
        // commit a wrong count.
        let inputs = untracked_inputs(root)?;
        let cause = if inputs.is_empty() {
            String::new()
        } else {
            format!(
                "\n  `regen` also reads file(s) here that are not committed, so a block it wrote in \
                 this checkout is not the commit's:\n    {}\n  Commit or remove those first.",
                inputs.join("\n    ")
            )
        };
        bail!(
            "the checkout differs from HEAD, by more than refreshed REGEN blocks, in {} file(s):\n{}\n  \
             If that is what `phase run` landed, `git reset --hard HEAD` syncs it; if it is work \
             in progress, commit or stash it. Nothing was merged.{cause}",
            foreign.len(),
            foreign
                .iter()
                .map(|f| format!("    {f}"))
                .collect::<Vec<_>>()
                .join("\n")
        );
    }

    let base_ref = format!("refs/heads/{}", r.baseline);
    let base_old = git(root, None, &["rev-parse", "--verify", &base_ref], None)?;
    if baseline_ahead(root, &base_old)? > 0 {
        bail!(
            "{} — and resolving them is not this tool's to do.\n  \
             {}, run `yidam phase settle` again, then `--merge`. Nothing was merged.",
            moved_on(r),
            catch_up(r)
        );
    }
    if let Some(at) = &r.baseline_at {
        bail!(
            "{} is checked out in another worktree, at {}, and moving its ref would leave that \
             checkout looking as if somebody had reverted the phase. Nothing was merged.\n  \
             Write the merge there yourself, which moves its files too:\n\n  {}",
            r.baseline,
            at.display(),
            by_hand(r)
        );
    }

    // The index, not the tip: the tip's tree plus the blocks `settle` refreshed and staged,
    // and nothing else, which the check above established (RFC-0054 §2.1). They were
    // generated for this merge as their carrier — its parents are the baseline and the tip,
    // and the baseline is the tip's ancestor — so the merge holds current blocks and no
    // `regen:` commit lands on the phase branch before it.
    let tip = git(root, None, &["rev-parse", "HEAD"], None)?;
    let tree = git(root, None, &["write-tree"], None)?;
    let refreshed = if r.regen.staged.is_empty() {
        String::new()
    } else {
        format!(
            " It carries the REGEN blocks settle refreshed in {}.",
            r.regen.staged.join(", ")
        )
    };
    let message = format!(
        "{subject}\n\n\
         Written by `yidam phase settle --merge`. {} was an ancestor of {}, so this tree is the \
         phase's tip as settle checked it, and nothing was resolved.{refreshed}\n",
        r.baseline, r.branch
    );
    let sha = crate::git::Git::new(root)
        .args(["commit-tree", &tree, "-p", &base_old, "-p", &tip, "-F", "-"])
        .env("GIT_AUTHOR_NAME", who().name)
        .env("GIT_AUTHOR_EMAIL", who().email)
        .stdin(message.into_bytes())
        .run()?;
    git(
        root,
        None,
        &["update-ref", &base_ref, &sha, &base_old],
        None,
    )
    .with_context(|| {
        format!(
            "{} moved while the merge was being written; the merge was not landed",
            r.baseline
        )
    })?;

    // Trivial by construction: the baseline's tree is now the tree checked out.
    let switched = crate::git::Git::new(root)
        .args(["switch", "--quiet", &r.baseline])
        .succeeded();
    let deleted = switched
        && crate::git::Git::new(root)
            .args(["branch", "--quiet", "-d", &r.branch])
            .succeeded();

    // No REGEN refresh after the merge, and none is needed. Every block is a function of the
    // tree and the carrier's ancestry (#647's contract, RFC-0054 §2.4), and this merge's tree
    // holds the blocks `settle` generated for it. The
    // rework a hand merge left behind — a `regen` on the baseline straight after it — came
    // from merging onto a baseline that had moved on, which the ancestor check refuses.
    // `settle_merge_leaves_the_baseline_passing_regen_check` holds it.

    Ok(Merged {
        regen: None,
        merge: short_of(root, &sha),
        subject,
        switched,
        deleted,
    })
}

/// The REGEN step of `settle`: check, refresh, stage, check again.
///
/// Through [`crate::cmd::stale_blocks`] and [`crate::cmd::refresh_quietly`], which walk the
/// one generator list `yidam regen` walks. A list here would be the third list that command
/// exists to have prevented, and it would be wrong in the direction nobody looks — a
/// generator added there and not here is a block this step calls current and CI calls stale.
///
/// A generator that refuses what it read is a phase that is not ready, not a command that failed:
/// the blocks cannot be shown to hold, and the reader is told which file to mend (#2893).
fn settle_regen(root: &Path) -> Result<RegenSettle> {
    let unclaimed = crate::cmd::unclaimed_blocks_at(root, "HEAD")?;
    let blocks = match settle_blocks(root) {
        Ok(blocks) => blocks,
        Err(e) => match e.downcast_ref::<crate::cmd::RegenFailed>() {
            Some(failed) => Blocks {
                failed: Some(failed.to_string()),
                ..Blocks::default()
            },
            None => return Err(e),
        },
    };
    Ok(RegenSettle {
        passed: blocks.stale.is_empty()
            && blocks.failed.is_none()
            && blocks.unchecked.is_none()
            && unclaimed.is_empty(),
        stale: blocks.stale,
        unclaimed,
        staged: blocks.staged,
        dirty: blocks.dirty,
        failed: blocks.failed,
        untracked: blocks.untracked,
        hidden: blocks.hidden,
        absent: blocks.absent,
        unchecked: blocks.unchecked,
    })
}

/// What [`settle_blocks`] found, in [`RegenSettle`]'s words.
#[derive(Default)]
struct Blocks {
    stale: Vec<crate::regen::Stale>,
    staged: Vec<String>,
    dirty: Vec<String>,
    untracked: bool,
    hidden: bool,
    absent: Vec<Absent>,
    failed: Option<String>,
    unchecked: Option<String>,
}

/// Whether the blocks hold is asked of the commit: `regen` is run in a checkout of it alone, and
/// what it writes there is what `regen --check` holds the commit to anywhere. What lies in this
/// checkout can only explain an answer. Deciding from it means listing whatever a generator might
/// read, and each such list has missed one (#2893, #2919).
fn settle_blocks(root: &Path) -> Result<Blocks> {
    use crate::cmd::Refreshed;
    // A scratch checkout is made under git's directory. Without one nothing is known of the
    // commit's blocks, and "ready" says that they were checked (#2919).
    if let Some(why) = crate::worktree::write_blocked(root) {
        return Ok(Blocks {
            unchecked: Some(why),
            ..Blocks::default()
        });
    }
    let stale_here = || {
        crate::cmd::stale_blocks(Some(root), crate::regen::Carrier::Next)
            .map_err(|e| crate::cmd::RegenFailed(format!("in this checkout: {e:#}")))
    };
    let mut stale = stale_here()?;
    let mut edited = edited(root)?;
    // What the index holds against `HEAD`, kept below to what a refresh of `HEAD` writes. The rest
    // of the index is somebody's work in progress, and `phase run`'s record on a checkout it left
    // behind; neither is this step's to describe. By content and not by file: text staged beside
    // a block is somebody's, however current the block (#2843).
    let mut staged = staged_against(root, "HEAD")?;

    let ask = match stale.is_empty() {
        // A shallow clone is refused with the reason, but not where `HEAD` carries no block.
        true => !crate::git::is_shallow(root) || crate::cmd::carries_a_block(root, "HEAD"),
        // Refreshed only where nothing tracked is edited.
        false => edited.is_empty(),
    };
    if staged.is_empty() && !ask {
        let dirty = match stale.is_empty() {
            true => Vec::new(),
            false => edited,
        };
        return Ok(Blocks {
            stale,
            dirty,
            ..Blocks::default()
        });
    }
    let head = Refreshed::head(root)?;
    // A refresh that an earlier `settle` staged is no edit, so what it says is asked again as it
    // was then.
    let other = staged_against(root, &head.tree)?;
    let here = listed(root, &["diff", "--name-only", "--no-renames", &head.tree])?;
    edited.retain(|f| !staged.contains(f) || other.contains(f) || here.contains(f));
    let others = untracked_candidates(root)?;
    let mut dirty = Vec::new();
    let mut untracked = false;
    let mut hides = false;
    let mut absent = Vec::new();
    if !stale.is_empty() && !edited.is_empty() {
        dirty.clone_from(&edited);
    } else if !stale.is_empty() {
        dirty = head.read_by_regen(root, &others)?;
        untracked = !dirty.is_empty();
        if dirty.is_empty() {
            let files = refresh_of(root, &head.tree)?;
            // All of the refresh or none of it, so nothing is staged beside a block left stale.
            absent = not_here(root, &files)?;
            if !absent.is_empty() {
                stale.clone_from(&head.stale);
            }
            if absent.is_empty() {
                dirty = hidden(root)?;
                dirty.retain(|f| files.iter().any(|(file, _)| file == f));
                hides = !dirty.is_empty();
            }
            if absent.is_empty() && !hides {
                take_refresh(root, &head.tree, &files)?;
                staged = staged_against(root, "HEAD")?;
                // Asked of the commit again rather than assumed: a generator that reads outside
                // the tree writes a block that is stale the moment it is written, which is
                // #895's defect. A block stale in this checkout alone is none of that. It lacks
                // what a sparse checkout leaves out, and what is merged is the commit's.
                stale = match head.others_stale(&others) {
                    true => stale_here()?,
                    false => Vec::new(),
                };
            }
        }
    }

    let other = staged_against(root, &head.tree)?;
    staged.retain(|p| !other.contains(p));
    // A refresh that is staged goes into the merge, or into the commit printed before it. Any
    // other change to the file leaves the commit's own block to be merged, so it excuses
    // nothing (#2919).
    let mut committed = head.stale.clone();
    committed.retain(|s| !staged.contains(&s.file));
    if stale.is_empty() && !committed.is_empty() {
        let mut files = refresh_of(root, &head.tree)?;
        files.retain(|(f, _)| committed.iter().any(|s| s.file == *f) && !edited.contains(f));
        absent = not_here(root, &files)?;
        // No edit here explains a block in a file that was left out, so that is said first.
        let left_out = absent.iter().any(|a| a.left_out);
        if !left_out {
            dirty = head.read_by_regen(root, &others)?;
        }
        // Not ready even where nothing explains it. What is edited here may be what the block
        // counts, or hold the refresh, so those files are the ones to settle first.
        edited.retain(|f| !staged.contains(f));
        let explained = !dirty.is_empty() || !edited.is_empty();
        if explained && !left_out {
            absent.clear();
        }
        untracked = absent.is_empty() && (!dirty.is_empty() || edited.is_empty());
        if absent.is_empty() && !untracked {
            dirty = edited;
        } else if absent.is_empty() && dirty.is_empty() {
            // A refresh, or an edit beside the block, that git was told not to show.
            dirty = hidden(root)?;
            dirty.retain(|f| committed.iter().any(|s| s.file == *f));
            hides = !dirty.is_empty();
            untracked = !hides;
        }
        stale = committed;
    }
    if !absent.is_empty() {
        dirty = absent.iter().map(|a| a.file.clone()).collect();
    }

    Ok(Blocks {
        stale,
        staged,
        dirty,
        untracked,
        hidden: hides,
        absent,
        failed: None,
        unchecked: None,
    })
}

/// The files that the refresh of `HEAD` in `tree` changes, and whether `HEAD` holds each.
fn refresh_of(root: &Path, tree: &str) -> Result<Vec<(String, bool)>> {
    let of = |filter| {
        let args = ["diff", "--name-only", "--no-renames", filter, "HEAD", tree];
        listed(root, &args)
    };
    let held = of("--diff-filter=a")?.into_iter().map(|f| (f, true));
    let added = of("--diff-filter=A")?.into_iter().map(|f| (f, false));
    Ok(held.chain(added).collect())
}

/// Which of `files`, from [`refresh_of`], cannot be written here without touching something that is
/// not the tracked file: one that is missing, or that has something else in its place or in the
/// place of a folder it is in.
///
/// `git restore` replaces whatever is there, and git is not asked: it was told to pass over a file
/// that is flagged, so it names none of this (#2919).
fn not_here(root: &Path, files: &[(String, bool)]) -> Result<Vec<Absent>> {
    let mut out = Vec::new();
    for (file, held) in files {
        let mut occupied = None;
        let mut missing = false;
        let mut at = std::path::PathBuf::new();
        let mut parts = file.split('/').peekable();
        while let Some(part) = parts.next() {
            at.push(part);
            let last = parts.peek().is_none();
            let right = match root.join(&at).symlink_metadata() {
                Ok(m) if last => *held && m.is_file(),
                Ok(m) => m.is_dir(),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    missing = true;
                    break;
                }
                Err(e) => return Err(e).with_context(|| format!("looking for {file}")),
            };
            if !right {
                occupied = Some(crate::paths::slash(&at));
                break;
            }
        }
        if occupied.is_some() || (missing && *held) {
            out.push(Absent {
                file: file.clone(),
                left_out: *held,
                occupied,
            });
        }
    }
    // One deleted under `assume-unchanged` is an edit git does not show, and is named as that.
    if out.iter().any(|a| a.occupied.is_none()) {
        let hidden = hidden(root)?;
        out.retain(|a| a.occupied.is_some() || !hidden.contains(&a.file));
    }
    Ok(out)
}

/// Write and stage `files` as `tree` holds them. Each is replaced whole, so none may differ here
/// from `HEAD`, by [`edited`] or by [`hidden`], and none may be [`not_here`].
///
/// Taken from the commit's checkout and not generated here, where a file git ignores would be
/// counted (#2919).
fn take_refresh(root: &Path, tree: &str, files: &[(String, bool)]) -> Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    let source = format!("--source={tree}");
    let flags = flagged(root)?;
    crate::git::Git::new(root)
        .args(["restore", &source, "--staged", "--worktree"])
        .arg("--ignore-skip-worktree-bits")
        .paths(files.iter().map(|(f, _)| f))
        .run()
        .context("staging the refreshed REGEN blocks")
        .map_err(|e| explain_blocked(root, e, "The blocks were not refreshed"))?;
    // git writes a new entry for each, without the flags the person set on the old one.
    for (flag, on) in [
        (
            "--assume-unchanged",
            (|f| f.assumed) as fn(&Flagged) -> bool,
        ),
        ("--skip-worktree", |f| f.skipped),
    ] {
        let names: String = flags
            .iter()
            .filter(|f| on(f) && files.iter().any(|(file, _)| *file == f.file))
            .filter(|f| root.join(&f.file).symlink_metadata().is_ok())
            .map(|f| format!("{}\0", f.file))
            .collect();
        if !names.is_empty() {
            let args = ["update-index", flag, "-z", "--stdin"];
            git(root, None, &args, Some(&names)).context("putting back the flags of a file")?;
        }
    }
    Ok(())
}

/// A tracked file flagged by `git update-index`, so that git does not report a change to it.
struct Flagged {
    file: String,
    assumed: bool,
    skipped: bool,
}

fn flagged(root: &Path) -> Result<Vec<Flagged>> {
    // `<tag> <path>`. The tag is `S` for `skip-worktree`, and lower case for `assume-unchanged`.
    let entries = listed(root, &["ls-files", "-v"])?;
    let flagged = entries.iter().filter_map(|entry| {
        let (tag, file) = entry.split_once(' ')?;
        let f = Flagged {
            file: file.to_string(),
            assumed: tag.chars().all(|c| c.is_ascii_lowercase()),
            skipped: tag.eq_ignore_ascii_case("s"),
        };
        (f.assumed || f.skipped).then_some(f)
    });
    Ok(flagged.collect())
}

/// The tracked files that differ here from `HEAD` and that git was told not to report: flagged
/// `assume-unchanged` or `skip-worktree` by `git update-index`.
///
/// `git diff` does not name them, so [`edited`] does not (#2919). Asked of a copy of the index
/// with the flags taken off. A file that a sparse checkout leaves out carries the second flag too,
/// and is no edit.
fn hidden(root: &Path) -> Result<Vec<String>> {
    let left_out = |f: &Flagged| f.skipped && root.join(&f.file).symlink_metadata().is_err();
    let flagged: Vec<String> = flagged(root)?
        .into_iter()
        .filter(|f| !left_out(f))
        .map(|f| f.file)
        .collect();
    if flagged.is_empty() {
        return Ok(flagged);
    }
    let copy = TempIndex::new(root, "phase")?;
    let index = git(root, None, &["rev-parse", "--git-path", "index"], None)?;
    std::fs::copy(root.join(index.trim()), copy.path()).context("copying the index")?;
    let names: String = flagged.iter().map(|f| format!("{f}\0")).collect();
    for flag in ["--no-assume-unchanged", "--no-skip-worktree"] {
        let args = ["update-index", flag, "-z", "--stdin"];
        git(root, Some(copy.path()), &args, Some(&names))?;
    }
    let mut differ = crate::git::Git::new(root)
        .env("GIT_INDEX_FILE", copy.path())
        .args(["diff", "--name-only", "--no-renames", "HEAD"])
        .nul_fields()?;
    differ.retain(|f| flagged.contains(f));
    Ok(differ)
}

/// The tracked files whose content here differs from `HEAD`, staged or not.
///
/// Against `HEAD` rather than the index, because the checkout `phase run` leaves behind is the case:
/// the index and the tree agree with each other and both are one commit behind the branch. Without
/// rename detection, which drops the old path: a moved node is one the commit still counts there.
fn edited(root: &Path) -> Result<Vec<String>> {
    listed(root, &["diff", "--name-only", "--no-renames", "HEAD"])
}

/// The paths at which the index differs from `tree`.
///
/// Without rename detection, which names a renamed entry's new path and drops the old, and
/// whatever the person's own setting hides of a submodule: `write-tree` holds it (#2893). A git that
/// refuses is an error: read as no difference, it would pass every staged file as a refresh.
fn staged_against(root: &Path, tree: &str) -> Result<Vec<String>> {
    let index = ["diff", "--cached", "--name-only", "--no-renames"];
    let index = [&index[..], &["--ignore-submodules=none", tree]].concat();
    listed(root, &index)
}

/// The files whose state here is neither the commit's nor a refresh `settle` staged: the ones
/// `--merge` refuses over. `refreshed` is [`RegenSettle::staged`].
///
/// A file whose sides git could not return is one of them, as a staged change: that refuses the
/// merge, so nothing is written on a misreading.
fn merge_refuses(root: &Path, refreshed: &[String]) -> Result<Vec<MergeRefuses>> {
    let staged: Vec<String> = staged_against(root, "HEAD")?
        .into_iter()
        .filter(|p| !refreshed.contains(p))
        .collect();
    let specs: Vec<String> = staged
        .iter()
        .filter(|p| crate::regen::reads_regen(p))
        .flat_map(|p| [format!("HEAD:{p}"), format!(":{p}")])
        .collect();
    let blobs = crate::cmd::lint::history::read_blobs(root, &specs);
    let mut out: Vec<MergeRefuses> = staged
        .into_iter()
        .map(|file| {
            let sides = blobs
                .get(&format!("HEAD:{file}"))
                .zip(blobs.get(&format!(":{file}")));
            let outside = |text| crate::regen::outside_blocks(&file, text);
            match sides.is_some_and(|(was, is)| outside(was) == outside(is)) {
                true => Differs::StagedBlock.at(file),
                false => Differs::StagedChange.at(file),
            }
        })
        .collect();
    for file in listed(root, &["diff", "--name-only"])? {
        if !out.iter().any(|f| f.file == file) {
            out.push(Differs::UnstagedChange.at(file));
        }
    }
    Ok(out)
}

/// The largest untracked file looked at, in bytes. Each one is copied, and what a block reads is
/// text a person wrote.
const READ_WHOLE: u64 = 1024 * 1024;

/// The untracked files that may explain a block the commit contradicts.
///
/// For the explanation only: whether the phase is ready is asked of the commit, so a file this
/// leaves out costs its name and nothing else (#2919). It leaves out one over [`READ_WHOLE`], one
/// that cannot be opened, and what an untracked repository holds, which git names by its folder.
///
/// None that git ignores is listed, because no block reads one (#3232).
fn untracked_candidates(root: &Path) -> Result<Vec<String>> {
    let mut others = listed(root, &["ls-files", "--others", "--exclude-standard"])?;
    others.retain(|p| {
        let at = root.join(p);
        let small = std::fs::metadata(&at).is_ok_and(|m| m.is_file() && m.len() <= READ_WHOLE);
        small && std::fs::File::open(at).is_ok()
    });
    Ok(others)
}

/// The untracked files that change what `regen` writes, or none where no block reads one.
///
/// A generator walks the disk, so an untracked node is counted in a block the commit's own node
/// count contradicts. That is asked by generating with each and without it, in a scratch checkout.
fn untracked_inputs(root: &Path) -> Result<Vec<String>> {
    let others = untracked_candidates(root)?;
    if others.is_empty() {
        return Ok(others);
    }
    crate::cmd::Refreshed::head(root)?.read_by_regen(root, &others)
}

/// The paths a `git diff --name-only` or `git ls-files` lists.
fn listed(root: &Path, args: &[&str]) -> Result<Vec<String>> {
    crate::git::Git::new(root).args(args).nul_fields()
}

/// The subject of the `regen:` commit the printed sequence opens with.
fn regen_subject(slug: &str) -> String {
    format!("regen: REGEN blocks refreshed to settle {slug}")
}

/// The drafted subject. `ran` is how many steps were invoked, which is what a phase that changed
/// no file has to say for itself.
fn merge_subject(slug: &str, commits: usize, files: usize, ran: usize) -> String {
    if files == 0 && ran > 0 {
        return format!(
            "phase: {slug} — {ran} step{} run, no file changed on the branch",
            if ran == 1 { "" } else { "s" }
        );
    }
    format!(
        "phase: {slug} — {commits} commit{} across {files} file{}",
        if commits == 1 { "" } else { "s" },
        if files == 1 { "" } else { "s" }
    )
}

/// The commands a person writes the merge with, one per line.
///
/// The `regen:` commit names no path, because a path would take that file from the working tree
/// and with it an edit nobody staged. So where there is one, this is printed only while nothing but
/// the refresh is staged: see [`staged_by_hand`].
///
/// `git switch <baseline>` is refused where another worktree holds the baseline, so there the
/// merge is run in that worktree, which moves its files with its branch. This checkout then
/// leaves the phase before it is deleted: git keeps a branch that is checked out.
fn by_hand(r: &SettleReport) -> String {
    let mut lines = Vec::new();
    if !r.regen.staged.is_empty() {
        lines.push(format!("git commit -m \"{}\"", regen_subject(&r.phase)));
    }
    let merge = format!("merge --no-ff -m \"{}\" {}", r.subject, r.branch);
    match &r.baseline_at {
        None => {
            lines.push(format!("git switch {}", r.baseline));
            lines.push(format!("git {merge}"));
            lines.push(format!("git branch -d {}", r.branch));
        }
        Some(at) => {
            let there = format!("git -C \"{}\"", at.display());
            lines.push(format!("{there} {merge}"));
            lines.push("git switch --detach".to_string());
            lines.push(format!("{there} branch -d {}", r.branch));
        }
    }
    lines.join("\n  ")
}

/// Whether something is staged that is no refresh. A printed `regen:` commit would take it (#2893).
fn staged_by_hand(files: &[MergeRefuses]) -> bool {
    files.iter().any(|f| f.reason != Differs::UnstagedChange)
}

/// The files `--merge` would refuse over, beside a phase that is ready (#2896).
fn render_merge_refuses(files: &[MergeRefuses]) -> String {
    let mut out = format!(
        "`--merge` refuses while {} file(s) here differ from the commit:\n",
        files.len()
    );
    for f in files {
        let _ = writeln!(out, "    {}  ({})", f.file, f.because);
    }
    out.push_str(
        "  If that is what `phase run` landed, `git reset --hard HEAD` syncs it. Otherwise commit them\n  \
         on the phase, or unstage and move them out. Then run `yidam phase settle` again.\n\n",
    );
    out
}

/// The warning over a baseline that has moved on, or nothing (#3314).
///
/// A branch with no commit of its own has nothing to merge, so there it is not said.
fn render_moved_on(r: &SettleReport) -> String {
    if r.baseline_ahead == 0 || r.commits == 0 {
        return String::new();
    }
    format!(
        "Warning: {}.\n  \
         It has {} commit(s) that the phase lacks. A check that passes here does not show that\n  \
         the merged tree passes it.\n  \
         {}, then run `yidam phase settle` again.\n\n",
        moved_on(r),
        r.baseline_ahead,
        catch_up(r)
    )
}

fn render_settle(r: &SettleReport) -> String {
    let mut out = format!("{} — {} phase\n\n", r.branch, r.r#type);
    let _ = writeln!(
        out,
        "  {} commit(s) ahead of {}, touching {} file(s) besides its own record",
        r.commits,
        r.baseline,
        r.outputs.len()
    );
    if r.outputs.is_empty() && r.ran > 0 {
        let _ = writeln!(
            out,
            "  {} step(s) ran and changed no file here, on its record's word",
            r.ran
        );
    }
    if !r.remaining.is_empty() {
        let _ = writeln!(
            out,
            "  {} step(s) of the plan never completed: {}",
            r.remaining.len(),
            r.remaining.join(", ")
        );
    }
    if let Some(s) = &r.revision_skew {
        let _ = writeln!(
            out,
            "  the kuten moved under this phase: opened at revision {}, held {}",
            s.recorded.map_or("none".to_string(), |v| v.to_string()),
            s.held.map_or("none".to_string(), |v| v.to_string()),
        );
    }
    if !r.regen.staged.is_empty() {
        let _ = writeln!(
            out,
            "  {} file(s) with refreshed REGEN blocks staged for the `regen:` commit: {}",
            r.regen.staged.len(),
            r.regen.staged.join(", ")
        );
    }
    out.push('\n');
    out.push_str(&render_moved_on(r));

    if !r.ready {
        out.push_str("Not ready to settle.\n");
        if !r.regen.passed {
            out.push_str(&render_regen_refusal(&r.regen));
        }
        let idle = r.outputs.is_empty() && r.ran == 0;
        if idle {
            out.push_str(
                "\n  Nothing here is this phase's own work. It leaves the baseline as it was, but for\n  \
                 the record `yidam phase start` committed and any REGEN block refreshed since. A phase\n  \
                 that looked and found nothing says so in a question node, and that node is an output.\n",
            );
        }
        if idle || r.commits == 0 || !r.remaining.is_empty() {
            let _ = write!(
                out,
                "\n  \
                 PHASES.md: a phase that never produces commits is an open inquiry thread, not\n  \
                 a settled phase. If it has stalled, open a question naming what is blocking it\n  \
                 and return to {}.\n",
                r.baseline
            );
        }
        return out;
    }

    if let Some(m) = &r.merged {
        let mut out = render_merged(r, m, out);
        out.push_str(&render_upstream(&r.upstream));
        return out;
    }

    let who_writes = match &r.baseline_at {
        None if r.baseline_ahead > 0 => {
            format!(
                "it. `--merge` refuses until the phase holds {}:",
                r.baseline
            )
        }
        None => "it, or `--merge` writes it:".to_string(),
        Some(at) => format!(
            "it. {} is checked out at {}, so it is written there and\n`--merge` refuses:",
            r.baseline,
            at.display()
        ),
    };
    if !r.merge_refuses.is_empty() {
        out.push_str(&render_merge_refuses(&r.merge_refuses));
    }
    if !r.regen.staged.is_empty() && staged_by_hand(&r.merge_refuses) {
        let _ = write!(
            out,
            "Ready. `phase:` is an epistemic verb, so a person writes the merge. The commands are\n\
             printed once only the refreshed blocks are staged. The drafted subject:\n\n  {}\n",
            r.subject
        );
        out.push_str(&render_upstream(&r.upstream));
        return out;
    }
    let _ = write!(
        out,
        "Ready. `phase:` is an epistemic verb, so this drafts the merge and a person writes\n\
         {who_writes}\n\n  {}\n\n\
         The subject is a draft. Replace the tally with what the phase produced; it is checked\n\
         against the vocabulary like any other commit, and a git-generated one is exempt.\n",
        by_hand(r)
    );
    if !r.regen.staged.is_empty() {
        out.push_str(
            "\nThe refreshed blocks are staged and not committed. `--merge` writes them into the\n\
             merge itself, one commit. By hand, `git merge --no-ff` refuses a dirty index, so the\n\
             `regen:` commit goes first and lands on the phase branch.\n",
        );
    }
    out.push_str(&render_upstream(&r.upstream));
    out
}

/// What `--merge` wrote, and what is left for a person.
fn render_merged(r: &SettleReport, m: &Merged, mut out: String) -> String {
    let _ = writeln!(out, "  {} {}  (onto {})", m.merge, m.subject, r.baseline);
    out.push('\n');
    match (m.switched, m.deleted) {
        (true, true) => {
            let _ = writeln!(out, "Merged. On {}; {} is deleted.", r.baseline, r.branch);
        }
        (true, false) => {
            let _ = write!(
                out,
                "Merged. On {}; git kept {}, so delete it:\n\n  git branch -d {}\n",
                r.baseline, r.branch, r.branch
            );
        }
        (false, _) => {
            let _ = write!(
                out,
                "Merged. git refused to switch the checkout, so it is still on {}:\n\n  \
                 git switch {}\n  git branch -d {}\n",
                r.branch, r.baseline, r.branch
            );
        }
    }
    out.push_str(
        "\nWritten under the `yidam phase` author, with you as committer. Nothing was pushed.\n",
    );
    out
}

/// Why the REGEN blocks stop the phase closing, and what clears each reason.
fn render_regen_refusal(g: &RegenSettle) -> String {
    let mut out = String::new();
    if let Some(failed) = &g.failed {
        let _ = write!(
            out,
            "\n  {}\n  \
             So no block could be compared. Correct what it names and commit that on the phase.\n  \
             Then run `yidam phase settle` again.\n",
            failed.replace('\n', "\n  ")
        );
    }
    if let Some(why) = &g.unchecked {
        let _ = write!(
            out,
            "\n  The REGEN blocks of the commit were not checked, so nothing says they hold:\n  {why}\n"
        );
    }
    if !g.absent.is_empty() {
        out.push_str(&render_absent(g));
    } else if g.untracked && g.dirty.is_empty() {
        let _ = writeln!(
            out,
            "\n  {} REGEN block(s) differ from what the commit alone gives:",
            g.stale.len()
        );
        for s in &g.stale {
            let _ = writeln!(out, "    {}  ({})", s.file, s.generator);
        }
        out.push_str(
            "  Each counts a file that is not committed, and `settle` cannot tell which. Look for one\n  \
             that git ignores, one in a repository of its own, one over 1 MiB, or one yidam built.\n  \
             It can also be an edit to a file flagged `skip-worktree` or `assume-unchanged`.\n  \
             Commit it or move it out. Then run `yidam phase settle` again.\n",
        );
    } else if g.untracked {
        let _ = write!(
            out,
            "\n  {} REGEN block(s) depend on {} file(s) here that are not committed, so nothing was\n  \
             refreshed: the block would say what the commit does not hold.\n",
            g.stale.len(),
            g.dirty.len()
        );
        for f in &g.dirty {
            let _ = writeln!(out, "    {f}");
        }
        out.push_str(
            "  Commit them on the phase, or move them out. Then run `yidam phase settle` again.\n",
        );
    } else if !g.dirty.is_empty() {
        let _ = write!(
            out,
            "\n  {} REGEN block(s) stale, here or on the commit at HEAD, and the checkout differs\n  \
             from HEAD in {} file(s), so nothing was refreshed — a block generated from a tree\n  \
             that is not the commit's would not hold in CI.\n",
            g.stale.len(),
            g.dirty.len()
        );
        for f in &g.dirty {
            let _ = writeln!(out, "    {f}");
        }
        out.push_str(match g.hidden {
            true => {
                "  Each is flagged `skip-worktree` or `assume-unchanged`, so `git status` does not show\n  \
                 the change. Take the flag off with `git update-index --no-skip-worktree` or\n  \
                 `--no-assume-unchanged`, and commit or stash it. Then run `yidam phase settle` again.\n"
            }
            false => {
            "  If that is what `phase run` landed, `git reset --hard HEAD` syncs it; if it is\n  \
             work in progress, commit or stash it. Then run `yidam phase settle` again.\n"
            }
        });
    } else if !g.stale.is_empty() {
        let _ = write!(
            out,
            "\n  {} REGEN block(s) still stale after a refresh:\n",
            g.stale.len()
        );
        for s in &g.stale {
            let _ = writeln!(out, "    {}  ({})", s.file, s.generator);
        }
        out.push_str(
            "  A block that is stale the moment it is written reads something outside the\n  \
             tree. `yidam regen --check` reports the same; fix the generator's input.\n",
        );
    }
    if !g.unclaimed.is_empty() {
        let _ = write!(
            out,
            "\n  {} REGEN block(s) on the commit at HEAD name a command no generator writes:\n",
            g.unclaimed.len()
        );
        for u in &g.unclaimed {
            let _ = writeln!(out, "    {}  (yidam {})", u.file, u.generator);
        }
        out.push_str(
            "  `yidam regen` writes no block for those, so they keep whatever they hold.\n  \
             Correct the command or delete the block, and commit that on the phase.\n  \
             `yidam regen --check` lists the generators.\n",
        );
    }
    out
}

/// The files a refresh could not be written to because they are not here, and how to put them back.
fn render_absent(g: &RegenSettle) -> String {
    let mut out = format!(
        "\n  {} REGEN block(s) stale on the commit at HEAD. A refresh changes {} file(s) that this\n  \
         checkout does not hold, so nothing was refreshed:\n",
        g.stale.len(),
        g.absent.len()
    );
    for a in &g.absent {
        let _ = match &a.occupied {
            Some(at) => writeln!(out, "    {}  (something else is at {at})", a.file),
            None => writeln!(out, "    {}", a.file),
        };
    }
    if g.absent.iter().any(|a| a.occupied.is_some()) {
        out.push_str("  Move what is in the way somewhere else first.\n");
    }
    if g.absent.iter().any(|a| a.left_out) {
        out.push_str(
            "  A sparse checkout or a `skip-worktree` flag leaves a file out. `git sparse-checkout disable`\n  \
             writes every such file and takes off those flags.\n",
        );
    }
    out.push_str("  Then run `yidam phase settle` again.\n");
    out
}

#[cfg(test)]
mod tests;

/// `yidam phase`'s arguments (#1629).
//
// No `--root`, because `phase` has never taken one and moving its arguments changes no
// command line: it writes a ref, and with `settle --merge` a commit, into the repository it
// is run in. A second `///` paragraph here would be clap's long help for the command.
#[derive(clap::Args, Debug)]
pub struct PhaseArgs {
    #[command(subcommand)]
    sub: PhaseCommand,
}

impl PhaseArgs {
    /// Run `yidam phase` as these arguments ask.
    pub fn run(self) -> Result<()> {
        run(self.sub)
    }
}

#[cfg(test)]
mod args_tests {
    use clap::error::ErrorKind;
    use clap::Parser;

    use super::{PhaseArgs, PhaseCommand};

    #[derive(Parser)]
    struct PhaseArgsHarness {
        #[command(flatten)]
        args: PhaseArgs,
    }

    fn phase_args(argv: &[&str]) -> Result<PhaseArgs, clap::Error> {
        PhaseArgsHarness::try_parse_from(std::iter::once("phase").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn phase_declares_no_flag_and_three_subcommands_one_of_which_is_required() {
        assert!(crate::cmd::args::declared::<PhaseArgsHarness>().is_empty());
        let (required, names) = crate::cmd::args::subcommands::<PhaseArgsHarness>();
        assert!(required);
        assert_eq!(names, ["start", "run", "settle"]);
    }

    #[test]
    fn phase_each_subcommand_carries_its_own_fields() {
        match phase_args(&["start", "outcome-axis", "--type", "Investigation"])
            .unwrap()
            .sub
        {
            PhaseCommand::Start {
                name,
                kind,
                from,
                format,
            } => {
                assert_eq!(from, None);
                assert_eq!(name, "outcome-axis");
                assert_eq!(kind, "Investigation");
                assert!(!format.is_json());
            }
            other => panic!("start parsed as {other:?}"),
        }
        match phase_args(&["run", "--dry-run", "--format", "json"])
            .unwrap()
            .sub
        {
            PhaseCommand::Run { dry_run, format } => assert!(dry_run && format.is_json()),
            other => panic!("run parsed as {other:?}"),
        }
        match phase_args(&["settle", "--merge", "--summary", "two nodes"])
            .unwrap()
            .sub
        {
            PhaseCommand::Settle {
                merge,
                baseline,
                summary,
                format,
            } => {
                assert!(merge);
                assert_eq!(baseline, None);
                assert_eq!(summary.as_deref(), Some("two nodes"));
                assert!(!format.is_json());
            }
            other => panic!("settle parsed as {other:?}"),
        }
    }

    #[test]
    fn phase_refuses_no_subcommand_an_unknown_one_and_a_root() {
        let e = phase_args(&[]).unwrap_err();
        assert_eq!(
            e.kind(),
            ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
        );
        let e = phase_args(&["open"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::InvalidSubcommand);
        let e = phase_args(&["--root", "there", "run"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::UnknownArgument);
        let e = phase_args(&["start", "outcome-axis"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::MissingRequiredArgument);
        let e = phase_args(&["settle", "--summary", "two nodes"]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::MissingRequiredArgument);
    }
}
