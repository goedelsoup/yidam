//! `yidam practice` — a corpus's practice is in its history, written where it can be read.
//!
//! #287's charge, under the boundary RFC-0028 §8 decided: the document measures **conduct
//! against the declared kuten**, sharing `kuten check`'s divergence semantics — divergence
//! is a question, vintage is never divergence, and the document is regenerated, never
//! authored. Where a repository holds no kuten, it describes conduct without a baseline and
//! says so. The constitutional argument is made once, in that RFC, and cited rather than
//! remade here.
//!
//! # What the committed form may read
//!
//! The #647 contract: a gated REGEN block is a function of what every checkout of the
//! commit shares — the tree, and HEAD-ancestry history. So each sampled point's baseline is
//! read out of *that commit's own tree* (`git show <sha>:path`), never out of today's, and
//! nothing here reads a ref: the stalled-phases evidence the original sketch named is open
//! phase *branches*, and it stays with the live surfaces (`status`, `due`).
//!
//! # The fixed point
//!
//! A history-derived committed document would make its own gate unwinnable — the commit
//! that carries it changes the history it derives from, so `regen --check` would always find
//! it one commit stale. So the block in a carrier `C` reads `C`'s **strict ancestors** (`C^@`,
//! RFC-0054 §2.4): the carrier is never in the population it measures, whichever verb it
//! carries. That is what lets an authored commit carry its own refresh — `yidam run`'s
//! `compute:`, an amend by `regen --fold`, the merge `phase settle --merge` writes — instead
//! of a `regen:` commit after it. [`crate::regen::Carrier`] says which commit `C` is.
//!
//! `regen:` commits stay outside the population too. The hand-merge route still commits one
//! before `git merge`, and the merge's strict ancestors then hold the `regen:` and the phase
//! tip: excluding the first is what keeps that merge's block current.
//!
//! # A merge is counted and is never a point
//!
//! "Authored" is [`is_merge`]'s word: a merge git named (`Merge branch '…'`) is
//! outside the population, and a merge a person wrote is in it. That is what a phase share
//! needs, because `phase settle --merge` settles a phase *with* a `--no-ff` merge whose
//! subject is `phase:`; leave such merges out and the share reads 0 forever.
//!
//! A counted merge is never a sampled point either (#1392). Strict ancestry already keeps a
//! merge out of its own block; the rule stays so that a merge's block reads the same points as
//! the phase branch it closes, and settling a phase moves no reading. When main has not moved
//! since the branch, the document a merge carries is the one the branch's tip derived, byte
//! for byte.
//!
//! # What the block reads through, and what the gate holds it to
//!
//! The table names the commits it **reads through**, and its population is their ancestry
//! (#3111). On the base branch that is the carrier's parents, as above. On any other branch it
//! is where the branch left the base branch, so a pull request's own commits are not points
//! until they have landed. GitHub's *Rebase and merge* and *Squash and merge* give those
//! commits new ids, and a rebase drops an empty one: a table that sampled them was stale on
//! `main` the moment a green pull request landed.
//!
//! The writer finds the base branch through a ref ([`base_ref`]), which is the one thing here
//! a checkout does not share with every other. So the gate does not ask for the table the
//! writer would write. `regen --check` ([`crate::regen::Carrier::Checked`]) regenerates the
//! table through the commits the committed block names and compares that, which reads the
//! tree and the history alone. A block is stale there when it is not what this binary writes
//! for the commits it names, or when one of them is not in the history. It is not stale for
//! being behind: `yidam regen` brings it forward, and the gate cannot tell a commit that has
//! landed from one a merge button is about to rewrite.

use anyhow::{Context, Result};
use std::fmt::Write as _;
use std::path::Path;

use crate::git::subjects::{is_merge, read_subjects, split_scope, Subject};
use crate::kuten;

/// Where the document lives in a derived repository. A repository without one has opted
/// out, and the generator is a no-op there — which is what lets `yidam regen` run the same
/// list everywhere.
const FILE: &str = "PRACTICE.md";

/// What is said where git did not give the history. A table over what was left would read as
/// a history nobody had written (#3175).
const UNREAD: &str = "git could not be asked for the history PRACTICE.md reads";

/// The most points the series holds. Enough to show a trajectory, few enough that the
/// document reads as a document; `replay` is the surface for every-commit resolution.
const MAX_POINTS: usize = 8;

/// `yidam practice`, run directly.
///
/// Its entry point holds it in read mode, so the block is printed and not written; `yidam
/// regen practice` writes it (#2445). The other difference from the generator is the
/// absent-file arm: a generator stays silent
/// there (the repository opted out), but a person who *ran the command* asked for the
/// document and is owed the reason there is none — and the section that opts back in.
pub fn run(root: Option<&std::path::Path>) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    if !root.join(FILE).exists() {
        println!("There is no {FILE} here, so this corpus keeps no practice document.");
        println!("That is a supported state: the scaffold ships one, and a repository");
        println!("that predates it was never handed the marker.");
        println!();
        println!("To opt in, create {FILE} holding this, and `yidam regen` fills it:");
        println!();
        for line in PRACTICE_SECTION.lines() {
            println!("    {line}");
        }
        return Ok(());
    }
    block(Some(&root))
}

/// Write the `PRACTICE.md` REGEN block. The generator `yidam regen` runs.
pub fn block(root: Option<&std::path::Path>) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    // Not just an economy: `update_file_regen` would no-op on the absent file anyway, but
    // the series below walks the history once per sampled point, and a repository that
    // opted out should not pay for a document it does not keep.
    if !root.join(FILE).exists() {
        return Ok(());
    }
    let content = content(&root, crate::regen::carrier())?;
    crate::regen::emit(&content);
    crate::regen::update_file_regen(&root.join(FILE), "yidam practice", &content)
}

/// The document's text for this repository, as `carrier` asks for it.
///
/// The gate's answer and the writer's differ on purpose: see the module's "What the block
/// reads through".
fn content(root: &Path, carrier: crate::regen::Carrier) -> Result<String> {
    let declaration = kuten::read_declaration(root)?;
    let profile = match &declaration {
        Some(d) => kuten::read_profile(root, &d.name)?,
        None => None,
    };
    let carried = resolved(root, &population_revs(root, carrier)).context(UNREAD)?;
    let held = held(root, &carried);
    let (through, points) = if carrier == crate::regen::Carrier::Checked {
        let through = match held {
            Held::Through(ids) => ids,
            Held::Nothing => Vec::new(),
            Held::Lost(id) => {
                crate::stderr::log_line!("{}", lost_note(&id));
                landed(root, &carried).unwrap_or(carried)
            }
        };
        let points = series(root, &through)?;
        (through, points)
    } else {
        let target = landed(root, &carried).unwrap_or(carried);
        let fresh = series(root, &target)?;
        match held {
            // The table is the same through either, so the block keeps the commit it names:
            // a refresh that moves no row is not a change to commit.
            Held::Through(ids) if ids != target && series(root, &ids)? == fresh => (ids, fresh),
            _ => (target, fresh),
        }
    };
    Ok(render(
        declaration.as_ref(),
        profile.as_ref(),
        &points,
        &through,
    ))
}

// ── what the block reads through ──────────────────────────────────────────────

/// The sentence that names the commits a table reads through. [`named_through`] reads it back.
const THROUGH: &str = "Read through commit ";

/// What the committed block says it reads through.
#[derive(Debug, PartialEq)]
enum Held {
    /// It names none: the form a history with no authored commit gets, and every block
    /// written before the sentence existed.
    Nothing,
    /// The commits it names, each of them in the carrier's ancestry.
    Through(Vec<String>),
    /// A commit it names that the carrier's ancestry does not hold.
    Lost(String),
}

/// Read [`Held`] out of the committed file, against the commits the carrier's population
/// starts from.
fn held(root: &Path, carried: &[String]) -> Held {
    let text = std::fs::read_to_string(root.join(FILE)).unwrap_or_default();
    let Some(named) = named_through(&text) else {
        return Held::Nothing;
    };
    let mut ids = Vec::new();
    for name in named {
        let id = crate::git::Git::new(root)
            .args(["rev-parse", "--verify", "--quiet"])
            .rev(format!("{name}^{{commit}}"))
            .lines()
            .and_then(|out| out.into_iter().find(|l| is_id(l)))
            .filter(|id| carried.iter().any(|c| is_ancestor(root, id, c)));
        match id {
            Some(id) => ids.push(id),
            None => return Held::Lost(name),
        }
    }
    Held::Through(ids)
}

/// The ids in a block's [`THROUGH`] sentence, or `None` where it has no such sentence.
fn named_through(text: &str) -> Option<Vec<String>> {
    let rest = text.lines().find_map(|l| l.strip_prefix(THROUGH))?;
    Some(
        rest.split('`')
            .skip(1)
            .step_by(2)
            .map(str::to_string)
            .collect(),
    )
}

/// What a gate says beside "stale" when the block names a commit the history does not hold:
/// the cause is not a forgotten `regen`, and the remedy text for that one does not name it.
fn lost_note(id: &str) -> String {
    format!(
        "{FILE} reads through `{id}`, and this history holds no such commit. A rebase or \
         squash merge, or a force-push, gave that commit a new id after the block was written. \
         Run `yidam regen practice` and commit the result. A block written on a branch where \
         the base branch is known (`origin/HEAD`, `origin/main`, `origin/master`, `main` or \
         `master`) names only commits already on it, and no merge method moves it."
    )
}

/// Full ids for `revs`, in git's order. `HEAD^@` is every parent of `HEAD`.
///
/// None where there is no commit yet, and an error where git did not answer (#3175).
fn resolved(root: &Path, revs: &[&str]) -> Result<Vec<String>> {
    if revs.is_empty() {
        return Ok(Vec::new());
    }
    let read = crate::git::Git::new(root)
        .arg("rev-parse")
        .revs(revs)
        .run()
        .map_err(|why| crate::git::said("rev-parse", &why));
    Ok(crate::git::asked::asked(root, read)?
        .lines()
        // `rev-parse` prints the separator a revision is passed behind.
        .filter(|l| is_id(l))
        .map(str::to_string)
        .collect())
}

fn is_id(line: &str) -> bool {
    !line.is_empty() && line.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_ancestor(root: &Path, older: &str, newer: &str) -> bool {
    crate::git::Git::new(root)
        .args(["merge-base", "--is-ancestor"])
        .revs([older, newer])
        .succeeded()
}

/// The base branch as this clone knows it: the revision to read, and the branch's name.
///
/// The remote's before the local one, because a pull request lands on the remote's. A stale
/// one is safe: it names an older commit, and that commit has still landed.
fn base_ref(root: &Path) -> Option<(String, String)> {
    let remote_head = crate::git::Git::new(root)
        .args([
            "symbolic-ref",
            "--quiet",
            "--short",
            "refs/remotes/origin/HEAD",
        ])
        .try_run();
    let named = ["origin/main", "origin/master", "main", "master"];
    let found = remote_head
        .iter()
        .map(String::as_str)
        .chain(named)
        .find(|rev| crate::git::names_commit(root, rev).unwrap_or(false))
        .map(|rev| {
            let branch = rev.strip_prefix("origin/").unwrap_or(rev);
            (rev.to_string(), branch.to_string())
        });
    found
}

/// Where the commits in `carried` left the base branch: what a table written off that branch
/// reads through.
///
/// `None` on the base branch itself, where no merge button rewrites a commit and the table
/// reads through `carried` as it always did. `None` too where no base branch is known, or it
/// shares no history with `carried`.
fn landed(root: &Path, carried: &[String]) -> Option<Vec<String>> {
    let (base, branch) = base_ref(root)?;
    let here = crate::git::Git::new(root)
        .args(["symbolic-ref", "--quiet", "--short", "HEAD"])
        .try_run();
    if carried.is_empty() || here.as_deref() == Some(branch.as_str()) {
        return None;
    }
    let mut left = Vec::new();
    for c in carried {
        let at = crate::git::Git::new(root)
            .arg("merge-base")
            .revs([base.as_str(), c.as_str()])
            .lines()?
            .into_iter()
            .find(|l| is_id(l))?;
        if !left.contains(&at) {
            left.push(at);
        }
    }
    // A merge in progress has two, and one usually holds the other.
    let newest = left
        .iter()
        .filter(|a| !left.iter().any(|b| b != *a && is_ancestor(root, a, b)))
        .cloned()
        .collect();
    Some(newest)
}

// ── the series ────────────────────────────────────────────────────────────────

/// One sampled point: the corpus's conduct as of one commit, read against the declaration
/// that commit's own tree held.
#[derive(Debug, PartialEq)]
struct Point {
    /// Abbreviated commit id — display only; the full id pins the reads.
    sha: String,
    /// Author date, UTC. Rendered as a date: a conduct series is about seasons, not seconds.
    date: String,
    /// Authored, non-`regen:` commits reachable from here — a person's merges included.
    commits: usize,
    phase_share: String,
    off_vocabulary_share: String,
    /// Population commits left out of the shares because each of their paths lies in the
    /// `[object] paths` that point's own tree declared (RFC-0062). Zero where none is.
    object_only: usize,
    /// The verdicts, in `kuten check`'s vocabulary — or the reason there are none.
    reading: String,
}

/// Whether a commit is in the population this document measures.
///
/// Authored (a git-generated merge subject names no verb anybody chose), and not a
/// `regen:` commit — the fixed point. The base verb, so `regen(blocks):` is excluded with
/// `regen:` for the same reason `phase(x):` counts with `phase:` in [`kuten::compare`]'s
/// world: the suffix is a spelling, not a different act.
fn in_population(s: &Subject) -> bool {
    !is_merge(&s.text, s.parents) && base_verb(&s.verb) != "regen"
}

/// Whether a commit in the population may be a sampled point: one parent, so never a merge.
/// See the module's "A merge is counted and is never a point".
fn is_checkpoint_candidate(s: &Subject) -> bool {
    in_population(s) && s.parents < 2
}

fn base_verb(verb: &str) -> &str {
    split_scope(verb).map_or(verb, |(base, _)| base)
}

/// Which of `len` chronological positions to sample: fixed checkpoints, never "the newest".
///
/// The positions are `0, stride, 2·stride, …` up to `len - 1`, where `stride` is the
/// smallest power of two that keeps the series to at most `max` points. A point's reading
/// is a function of its own commit alone, so the document moves only when the population
/// reaches the next checkpoint — not on every authored commit, which is what #1465 found
/// it cost: a sampler that always kept the newest commit made every authored commit owe a
/// `regen:`, a quarter of one corpus's history. The newest reading belongs to
/// `kuten check`, which writes nothing.
///
/// Powers of two, so a growing stride only ever *drops* points: doubling it keeps the even
/// checkpoints, and no point already shown is replaced by one beside it. Over a history of
/// `len` authored commits the document moves about `max · log2(len / max)` times.
///
/// Deterministic, which is what the gate needs — two checkouts of one commit must sample
/// the same points.
fn sample_indices(len: usize, max: usize) -> Vec<usize> {
    if len == 0 || max == 0 {
        return Vec::new();
    }
    let mut stride = 1usize;
    // `(len - 1) / stride + 1` points fall on the checkpoints; widen until they fit.
    while (len - 1) / stride + 1 > max {
        stride *= 2;
    }
    (0..len).step_by(stride).collect()
}

/// The sampled series, oldest first.
///
/// The positions come from the population's single-parent commits, so a merge can neither
/// be a point nor shift the stride. [`point`] still counts the merges behind each point.
///
/// The population is the ancestry of `through`, those commits included. None is no population:
/// `git log` given nothing would read `HEAD` instead.
fn series(root: &Path, through: &[String]) -> Result<Vec<Point>> {
    if through.is_empty() {
        return Ok(Vec::new());
    }
    let revs: Vec<&str> = through.iter().map(String::as_str).collect();
    let subjects = read_subjects(root, &revs).context(UNREAD)?;
    // Newest first from the reader; a conduct series reads forward.
    let mut candidates: Vec<&Subject> = subjects
        .iter()
        .filter(|s| is_checkpoint_candidate(s))
        .collect();
    candidates.reverse();
    let prefix = crate::git::prefix(root);
    sample_indices(candidates.len(), MAX_POINTS)
        .into_iter()
        .map(|i| point(root, &prefix, &candidates[i].hash))
        .collect()
}

/// The carrier's parents: the newest commits a block may read through.
///
/// [`next_parents`](crate::git::next_parents) when the block is for the commit about to be
/// made. `HEAD^@` when `HEAD` itself carries it, and none when `HEAD` is a root commit with no
/// parents to read — `git log` given nothing would read `HEAD` instead, and count the carrier.
fn population_revs(root: &Path, carrier: crate::regen::Carrier) -> Vec<&'static str> {
    use crate::regen::Carrier;
    let head_carries = match carrier {
        Carrier::Next => false,
        Carrier::Head => true,
        // `diff --quiet HEAD` covers the index and the working tree in one read, and it fails
        // where there is no `HEAD`, which reads as *not yet committed* — the next commit.
        Carrier::Checked => crate::git::Git::new(root)
            .args(["diff", "--quiet", "HEAD", "--", FILE])
            .succeeded(),
    };
    if !head_carries {
        return crate::git::next_parents(root);
    }
    let parents = crate::git::Git::new(root)
        .args(["rev-parse", "HEAD^@"])
        .try_run()
        .unwrap_or_default();
    if parents.trim().is_empty() {
        return Vec::new();
    }
    vec!["HEAD^@"]
}

/// Read one point: the measurement up to `sha`, against the baseline `sha`'s tree vendored.
///
/// Contemporaneous on purpose. Reading every point against *today's* declaration would
/// report a corpus's early history as divergent from a practice it had not yet adopted —
/// the vintage error, one level up. An adoption or a re-vendor appears as the reading
/// changing between points, which is the honest shape of the event.
fn point(root: &Path, prefix: &str, sha: &str) -> Result<Point> {
    let show = |path: &str| show(root, sha, &format!("{prefix}{path}"));
    let subjects = read_subjects(root, &[sha]).context(UNREAD)?;
    let population: Vec<&Subject> = subjects.iter().filter(|s| in_population(s)).collect();
    // The registers this point's own tree declared, for the reason the baseline below is
    // read there too: a declaration made later is not one the history was written under.
    let registers = show(".yidam/config.toml")
        .map_or_else(kuten::Registers::corpus_only, |t| historical_registers(&t));
    let m = kuten::commit_measurement(&population, &registers);

    let reading = match show(kuten::DECISION_PATH).and_then(|t| kuten::Declaration::parse(&t).ok())
    {
        None => "no kuten".to_string(),
        Some(d) => {
            let profile_rel = format!("{}/{}/kuten.yml", kuten::VENDORED_DIR, d.name);
            match show(&profile_rel).and_then(|t| kuten::Profile::parse(&t).ok()) {
                None => format!("kuten `{}` declared, no profile vendored", d.name),
                Some(mut p) => {
                    // The two slots a historical point cannot answer. `question_pressure`
                    // reads the corpus's *state* — its open questions as the working tree
                    // holds them — and no walk of `git show` reconstructs that honestly;
                    // a zero read as "no open questions" would fabricate a divergence at
                    // every point. `rubric` names score's criteria and measures nothing.
                    p.question_pressure = None;
                    p.rubric = None;
                    let vintage = show(".yidam/.vendor/prelude/GRAPH.md")
                        .map_or_else(kuten::Vintage::absent, |t| kuten::Vintage::read(&t));
                    reading_of(&kuten::compare(&p, &m, &vintage), d.revision != p.revision)
                }
            }
        }
    };

    let share = |n: usize| {
        if m.commits == 0 {
            "—".to_string()
        } else {
            kuten::percent(n as f64 / m.commits as f64)
        }
    };
    Ok(Point {
        sha: sha.chars().take(7).collect(),
        date: commit_date(root, sha)?,
        commits: m.commits,
        phase_share: share(m.phase_commits),
        off_vocabulary_share: share(m.off_vocabulary_commits),
        object_only: m.object_only_commits,
        reading,
    })
}

/// The registers one historical `.yidam/config.toml` declared.
///
/// **Reads `[object] paths` alone, not the whole [`crate::config::YidamConfig`].** Several of
/// its sections deny unknown fields, so a config from before such a key was renamed or removed
/// fails it, and a failed parse read as "no object" would quietly count that point's
/// object-only commits again — a jump in the shares that looks like a change in practice.
/// Only text that is not TOML at all, or a `paths` that is not a list of strings, reads as no
/// object.
fn historical_registers(text: &str) -> kuten::Registers {
    let paths = toml::from_str::<toml::Value>(text)
        .ok()
        .and_then(|v| {
            v.get("object")?
                .get("paths")?
                .as_array()?
                .iter()
                .map(|p| p.as_str().map(str::to_string))
                .collect::<Option<Vec<_>>>()
        })
        .unwrap_or_default();
    kuten::Registers::of_globs(paths)
}

/// The findings as one cell, in the verdict vocabulary `kuten check` prints.
fn reading_of(findings: &[kuten::Finding], revision_skew: bool) -> String {
    let mut parts: Vec<String> = findings
        .iter()
        .map(|f| format!("{} {}", f.slot, f.verdict.tag()))
        .collect();
    if parts.is_empty() {
        parts.push("declared, no bands".to_string());
    }
    if revision_skew {
        parts.push("revision skew".to_string());
    }
    parts.join(" · ")
}

/// A commit's author date, UTC — the runner's timezone must not move a committed block.
fn commit_date(root: &Path, sha: &str) -> Result<String> {
    let out = crate::git::Git::new(root)
        .args(["show", "-s", "--format=%at"])
        .rev(sha)
        .output()?;
    anyhow::ensure!(out.status.success(), "git show -s {sha} failed");
    let secs: u64 = String::from_utf8_lossy(&out.stdout).trim().parse()?;
    // The date half only: a series of seasons does not need seconds.
    Ok(crate::cmd::export::unix_to_iso(secs)[..10].to_string())
}

/// A file as one commit's tree holds it, named from the top of the repository: a caller puts
/// [`crate::git::prefix`] in front of a path named from the corpus root (#2826). `None` covers both "not there yet" and "not a
/// commit this clone has" — and the second cannot happen under `regen`'s own whole-history
/// precondition, which is the same clone-shape contract this block lives under.
fn show(root: &Path, sha: &str, path: &str) -> Option<String> {
    // `.output()`, not `.try_run()`: this is file content, and a trimmed file is not the file.
    let out = crate::git::Git::new(root)
        .arg("show")
        .rev(format!("{sha}:{path}"))
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

// ── rendering ─────────────────────────────────────────────────────────────────

/// Render the document from what was read. Pure, so every arm is testable without a
/// repository — the same split `kuten`'s `render_block` makes.
fn render(
    declaration: Option<&kuten::Declaration>,
    profile: Option<&kuten::Profile>,
    points: &[Point],
    through: &[String],
) -> String {
    let mut out = match (declaration, profile) {
        (Some(_), Some(p)) => format!(
            "**This corpus's practice is `{}`, at revision {}.** What follows is its \
             conduct, measured over its authored history and read, at each point, against \
             the declaration that point's own tree held — so an adoption or a re-vendor \
             appears as the reading changing, not as an error.\n",
            p.name, p.revision
        ),
        (Some(d), None) => format!(
            "**Kuten `{}` is declared and no profile is vendored to read it against.** \
             What follows is this corpus's conduct, measured; the readings below use \
             whatever baseline each point's own tree still held.\n",
            d.name
        ),
        _ => "_This repository holds no kuten._ What follows describes its conduct \
              without a baseline, and says so: the shares are measured, and nothing here \
              judges them.\n"
            .to_string(),
    };

    if points.is_empty() {
        out.push_str("\nNo authored history to read yet.\n");
    } else {
        out.push_str(
            "\n| commit | date | commits | phase share | off-vocabulary | reading |\n\
             |---|---|---|---|---|---|\n",
        );
        for p in points {
            let _ = writeln!(
                out,
                "| `{}` | {} | {} | {} | {} | {} |",
                p.sha, p.date, p.commits, p.phase_share, p.off_vocabulary_share, p.reading
            );
        }
    }
    if !through.is_empty() {
        let ids: Vec<String> = through.iter().map(|id| format!("`{id}`")).collect();
        let _ = writeln!(out, "\n{THROUGH}{}.", ids.join(" and "));
    }

    out.push_str(
        "\nThe population is authored commits: a merge git named and `regen:` commits are \
         outside it, so the commit that carries this document is never counted by it. A \
         merge a person wrote, such as the `phase:` merge that settles a phase, is counted. \
         Points sit at fixed checkpoints among the population's single-parent commits — \
         every first, second, fourth…, whichever keeps the series short — so the newest \
         commit is usually not a point. An authored commit moves this document only when it \
         reaches the next checkpoint, and a merge never does. The table reads through the \
         commit named above. Written on any branch but the base branch, that is where the \
         branch left it, so a pull request's commits become points once they have landed and \
         no merge method moves a row. `yidam regen --check` holds the table to the commit it \
         names, and `yidam regen` brings it forward. A `diverges` \
         reading is a question for a person, not a defect — a kuten binds nobody. \
         `yidam kuten check` reads today's corpus in full, including the corpus-state \
         metrics no historical point can reconstruct.",
    );
    // Only where something was left out, so a block in a repository that declares no
    // object reads byte for byte as it did before the scoping existed.
    // Every point that left something out is named, not only the newest: a narrowed glob can
    // leave the last point at zero while earlier rows still count the scoped population.
    let left_out: Vec<String> = points
        .iter()
        .filter(|p| p.object_only > 0)
        .map(|p| format!("{} at `{}`", p.object_only, p.sha))
        .collect();
    if !left_out.is_empty() {
        let _ = write!(
            out,
            " A commit that touches only the `[object] paths` its point's tree declared is \
             outside the population too, as `lint --commits` leaves it out, so the commits \
             column counts the scoped population: {}.",
            left_out.join(", ")
        );
    }
    out
}

// ── the scaffold's section ────────────────────────────────────────────────────

/// The document `sadhana/root/PRACTICE.md` ships, and the text [`run`] offers a repository
/// that predates it.
///
/// **A second copy, held equal by a test** — the same bargain `kuten adopt` strikes with
/// its `AGENTS.md` section, and for the same reason: the scaffold is consumed at genesis,
/// so an existing repository can only be handed the marker by the binary, and a mangled
/// copy fails silently (`update_file_regen` writes nothing where the marker is absent).
const PRACTICE_SECTION: &str = "\
# What this corpus has practiced

<!-- REGEN: yidam practice
Regenerated by: `yidam regen practice`
Fields: the kuten this corpus declares today, and a sampled series of points across its
        authored history — commit count, phase-commit share and off-vocabulary share at
        each point, read against the declaration that point's own tree held.
Reads: the git history (authored commits only — a merge git named and `regen:` commits
       are outside the population; a merge a person wrote, such as a `phase:` merge, is in
       it but is never a sampled point), and each sampled commit's
       `.yidam/decisions/kuten.yml`, vendored kuten profile and vendored `GRAPH.md`, via
       `git show`. Written off the base branch, it also reads where the branch left it:
       `origin/HEAD`, else the first of `origin/main`, `origin/master`, `main`, `master`.
-->
_Run `yidam regen practice` to populate._
<!-- /REGEN -->

A corpus's practice is in its history and is never derived from it by hand: this document
is regenerated, never authored. Each point is read against the declaration its own tree
held, so an adoption or a re-vendor appears as the reading changing — not as an error. A
kuten binds nobody: a `diverges` reading is a question for a person, not a defect.
";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regen::Carrier;

    /// The file as the scaffold ships it, reduced to its block.
    const EMPTY: &str = "<!-- REGEN: yidam practice\n-->\n_placeholder_\n<!-- /REGEN -->\n";

    /// Write the block as `yidam regen` would, into the working tree, and hand its text back.
    /// The next fixture commit stages everything, so it carries the block.
    fn generate(root: &Path) -> Result<String> {
        let path = root.join(FILE);
        if !path.exists() {
            std::fs::write(&path, EMPTY)?;
        }
        let text = content(root, Carrier::Next)?;
        let file = std::fs::read_to_string(&path)?;
        std::fs::write(
            &path,
            crate::regen::update_regen(&file, "yidam practice", &text),
        )?;
        Ok(text)
    }

    /// Whether `regen --check` would pass the committed block.
    fn current(root: &Path) -> bool {
        let file = std::fs::read_to_string(root.join(FILE)).unwrap();
        let text = content(root, Carrier::Checked).unwrap();
        crate::regen::update_regen(&file, "yidam practice", &text) == file
    }

    /// **The section [`run`] offers is the scaffold's, character for character** — the same
    /// guard `kuten adopt` carries, because the failure is the same: `update_file_regen`
    /// writes nothing at all when the marker it looks for is absent or malformed, so a
    /// drifted copy would leave the block permanently unfilled and say nothing about it.
    #[test]
    fn the_offered_section_is_the_scaffolds() {
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../sadhana/root/PRACTICE.md");
        let scaffold = std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} is unreadable ({e})", path.display()));
        assert!(
            scaffold.contains(PRACTICE_SECTION),
            "`sadhana/root/PRACTICE.md` no longer contains the section `yidam practice` \
             offers a retrofitting repository. A new repository would get one wording and \
             an existing one another, and the two are the same document."
        );
        assert!(
            PRACTICE_SECTION.contains("<!-- REGEN: yidam practice"),
            "the offered section carries no marker, so `yidam practice` would write \
             nothing into it — silently, which is how it fails"
        );
    }

    /// Deterministic, genesis kept, never more than asked for, strictly increasing. The
    /// gate's requirement: two checkouts of one commit must sample the same points.
    #[test]
    fn sampling_is_checkpoints_and_deterministic() {
        assert_eq!(sample_indices(0, 8), Vec::<usize>::new());
        assert_eq!(sample_indices(1, 8), vec![0]);
        assert_eq!(sample_indices(3, 8), vec![0, 1, 2]);
        assert_eq!(sample_indices(8, 8), (0..8).collect::<Vec<_>>());
        assert_eq!(sample_indices(9, 8), vec![0, 2, 4, 6, 8]);
        let picked = sample_indices(200, 8);
        assert_eq!(picked, vec![0, 32, 64, 96, 128, 160, 192]);
        assert_eq!(picked, sample_indices(200, 8));
        for len in 1..2000 {
            let p = sample_indices(len, 8);
            assert!(!p.is_empty() && p.len() <= 8, "len {len}: {p:?}");
            assert_eq!(p[0], 0, "len {len}: genesis dropped");
            assert!(p.windows(2).all(|w| w[0] < w[1]), "len {len}: {p:?}");
            assert!(*p.last().unwrap() < len, "len {len}: {p:?}");
        }
    }

    /// **#1465: the newest commit is not a point.** Growing the population moves the series
    /// only at a checkpoint, and a point once shown is never replaced by a neighbour — a
    /// growing stride only drops points. Counted over a long history, the document moves
    /// on a small fraction of authored commits, where the old sampler moved on every one.
    #[test]
    fn an_authored_commit_moves_the_series_only_at_a_checkpoint() {
        let mut moves = 0;
        for len in 2..=4000 {
            let (before, after) = (sample_indices(len - 1, 8), sample_indices(len, 8));
            if before != after {
                moves += 1;
                assert!(
                    after.iter().all(|i| before.contains(i) || *i == len - 1),
                    "len {len}: the series gained a point that is neither old nor the new \
                     checkpoint: {before:?} -> {after:?}"
                );
            } else {
                assert!(!after.contains(&(len - 1)));
            }
        }
        assert!(
            moves < 100,
            "{moves} of 3999 authored commits moved the series — not a checkpoint sampler"
        );
    }

    /// The fixed point's predicate: `regen:` is outside the population whatever it wears,
    /// and the exclusion is the base verb, not a prefix.
    #[test]
    fn regen_commits_are_outside_the_population() {
        let s = |verb: &str, text: &str, parents: usize| Subject {
            hash: "x".into(),
            verb: verb.into(),
            text: text.into(),
            parents,
            paths: vec![],
            body: String::new(),
        };
        assert!(!in_population(&s("regen", "regen: blocks", 1)));
        assert!(!in_population(&s("regen(blocks)", "regen(blocks): x", 1)));
        assert!(in_population(&s("establish", "establish: a thing", 1)));
        assert!(in_population(&s("phase(x)", "phase(x): done", 1)));
        // Not a prefix match: a different verb that starts with the word is read whole.
        assert!(in_population(&s("regenerate", "regenerate: hm", 1)));
        // Merges git named are outside for `measure`'s own reason: nobody chose their verb.
        assert!(!in_population(&s("Merge", "Merge branch 'x'", 2)));
        // #1392: a merge a person wrote is counted, and is never a point.
        let settled = s("phase", "phase: x settled", 2);
        assert!(in_population(&settled));
        assert!(!is_checkpoint_candidate(&settled));
        assert!(is_checkpoint_candidate(&s("phase", "phase: squashed", 1)));
    }

    #[test]
    fn the_unheld_arm_is_a_state_and_not_a_fault() {
        let text = render(None, None, &[], &[]);
        assert!(text.contains("holds no kuten"), "{text}");
        assert!(text.contains("without a baseline"), "{text}");
        assert!(text.contains("No authored history"), "{text}");
        assert!(text.contains("binds nobody"), "{text}");
        assert!(
            !text.to_lowercase().contains("fail"),
            "conduct without a baseline must not read as a failure: {text}"
        );
    }

    #[test]
    fn the_held_arm_names_the_practice_and_the_population_rule() {
        let profile = kuten::Profile::parse("kuten: inquiry\nrevision: 1\n").unwrap();
        let declaration = kuten::Declaration::parse("kuten: inquiry\nrevision: 1\n").unwrap();
        let points = vec![Point {
            sha: "abc1234".into(),
            date: "2026-01-02".into(),
            commits: 41,
            phase_share: "17.1%".into(),
            off_vocabulary_share: "0.0%".into(),
            object_only: 0,
            reading: "phases ok · vocabulary ok".into(),
        }];
        let text = render(
            Some(&declaration),
            Some(&profile),
            &points,
            &["f00d".to_string()],
        );
        assert!(text.contains("`inquiry`"), "{text}");
        assert!(text.contains("| `abc1234` | 2026-01-02 | 41 |"), "{text}");
        assert!(text.contains("\nRead through commit `f00d`.\n"), "{text}");
        assert_eq!(named_through(&text), Some(vec!["f00d".to_string()]));
        assert!(text.contains("that point's own tree held"), "{text}");
        assert!(
            text.contains("`regen:` commits are outside it") && text.contains("a merge never does"),
            "the population rule is the fixed point's public face: {text}"
        );
    }

    /// RFC-0062: every point that left a commit out is named, the newest or not, and a block
    /// where nothing was left out carries no sentence about it.
    #[test]
    fn every_point_that_left_commits_out_is_named() {
        let point = |sha: &str, object_only: usize| Point {
            sha: sha.into(),
            date: "2026-01-02".into(),
            commits: 41,
            phase_share: "17.1%".into(),
            off_vocabulary_share: "0.0%".into(),
            object_only,
            reading: "no kuten".into(),
        };
        let text = render(
            None,
            None,
            &[point("aaaaaaa", 12), point("bbbbbbb", 0)],
            &[],
        );
        assert!(text.contains("12 at `aaaaaaa`"), "{text}");
        assert!(!text.contains("at `bbbbbbb`"), "{text}");
        assert!(
            text.contains("commits column counts the scoped population"),
            "{text}"
        );

        let none = render(None, None, &[point("aaaaaaa", 0)], &[]);
        assert!(!none.contains("[object] paths"), "{none}");
    }

    /// A historical config is read for `[object] paths` alone, so a key today's config type
    /// refuses does not drop the point's scoping.
    #[test]
    fn a_historical_config_with_a_retired_key_keeps_its_object_paths() {
        // `[cluster]` denies unknown fields, so one retired key there fails the whole parse.
        let text = "[object]\npaths = [\"crates/**\"]\n[cluster]\nretired_key = true\n";
        assert!(toml::from_str::<crate::config::YidamConfig>(text).is_err());
        assert_eq!(historical_registers(text).globs(), ["crates/**"]);
        assert!(!historical_registers("[serve]\nact = true\n").declares_object());
        assert!(!historical_registers("not toml [[").declares_object());
    }

    /// The reading cell speaks `kuten check`'s vocabulary and never invents a fifth tag.
    #[test]
    fn a_reading_is_the_verdicts_or_the_reason_there_are_none() {
        use crate::kuten::{Finding, Verdict};
        let f = |slot: &'static str, verdict: Verdict| Finding {
            slot,
            metric: "m",
            verdict,
            declared: String::new(),
            measured: String::new(),
            question: None,
        };
        assert_eq!(
            reading_of(
                &[
                    f("phases", Verdict::Conforming),
                    f("vocabulary", Verdict::Divergent)
                ],
                false
            ),
            "phases ok · vocabulary diverges"
        );
        assert_eq!(reading_of(&[], false), "declared, no bands");
        assert_eq!(
            reading_of(&[f("phases", Verdict::Vintage)], true),
            "phases vintage · revision skew"
        );
    }

    /// **The fixed point, run for real.** The document generated before the `regen:` commit
    /// that carries it is byte-identical to the one generated after it — that is what makes the gate
    /// winnable — and an *authored* commit does move it, so the invariance is the
    /// exclusion working and not the generator ignoring history.
    #[test]
    fn a_regen_commit_does_not_move_the_document_and_an_authored_one_does() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        crate::git::fixture::init(root);
        let commit = |msg: &str| {
            std::fs::write(root.join("n"), msg).unwrap();
            crate::git::fixture::commit(root, msg);
        };
        commit("genesis: a corpus");
        commit("establish: one thing");
        commit("phase: a bound");

        let before = generate(root).unwrap();
        commit("regen: blocks refreshed");
        let after = generate(root).unwrap();
        assert_eq!(
            before, after,
            "a `regen:` commit moved the document it would carry — the gate is unwinnable"
        );

        commit("establish: another thing");
        let moved = generate(root).unwrap();
        assert_ne!(
            moved, after,
            "an authored commit did not move the document, so the invariance above is the \
             generator ignoring history rather than the population rule working"
        );
        assert!(moved.contains("no kuten"), "{moved}");
    }

    /// **#1465, run for real.** Past the point where every commit is a checkpoint, an
    /// authored commit that falls between checkpoints leaves the document byte-identical —
    /// so it owes no `regen:` — and the next one, landing on a checkpoint, moves it.
    #[test]
    fn an_authored_commit_between_checkpoints_does_not_move_the_document() {
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        crate::git::fixture::init(root);
        let commit = |msg: &str| {
            std::fs::write(root.join("n"), msg).unwrap();
            crate::git::fixture::commit(root, msg);
        };
        commit("genesis: a corpus");
        for i in 1..9 {
            commit(&format!("establish: thing {i}"));
        }
        // Nine authored commits: stride 2, checkpoints at 0, 2, 4, 6, 8 — the ninth is one.
        let nine = generate(root).unwrap();
        commit("establish: thing 9");
        let ten = generate(root).unwrap();
        assert_eq!(
            nine, ten,
            "the tenth authored commit is between checkpoints and still moved the document"
        );
        commit("establish: thing 10");
        let eleven = generate(root).unwrap();
        assert_ne!(
            ten, eleven,
            "the eleventh authored commit is a checkpoint and did not move the document"
        );
    }

    /// **#1392, run for real.** `phase settle --merge` commits the `regen:` on the phase branch
    /// and then the `--no-ff` `phase:` merge. The block the branch carried must still pass the
    /// gate on main after the merge. It reads through where the branch left main (#3111), so
    /// it names no commit of the phase. The merge must also be counted once main's own table
    /// moves, or the phase share it is the evidence for would read 0.
    #[test]
    fn a_phase_merge_is_counted_and_does_not_move_the_document() {
        use crate::git::fixture::{commit_at, git, git_out};
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        crate::git::fixture::init(root);
        // Strictly increasing dates, so `git log`'s order is the order written here.
        let mut hour = 0;
        let mut commit = |msg: &str| {
            hour += 1;
            std::fs::write(root.join("n"), msg).unwrap();
            commit_at(root, msg, &format!("2026-01-01T{hour:02}:00:00Z"));
        };
        commit("genesis: a corpus");
        for i in 1..4 {
            commit(&format!("establish: thing {i}"));
        }
        let left_main_at = git_out(root, &["rev-parse", "HEAD"]);
        git(root, &["switch", "-q", "-c", "phase/x"]);
        for i in 4..8 {
            commit(&format!("establish: thing {i}"));
        }
        let on_branch = generate(root).unwrap();
        commit("regen: blocks refreshed");
        assert_eq!(
            named_through(&on_branch),
            Some(vec![left_main_at.trim().to_string()]),
            "off the base branch the table stops where the branch left it: {on_branch}"
        );
        assert!(on_branch.contains("| 4 | 0.0% |"), "{on_branch}");
        assert!(
            current(root),
            "the branch's own block is stale on the branch"
        );

        git(root, &["switch", "-q", "main"]);
        git(
            root,
            &[
                "merge",
                "-q",
                "--no-ff",
                "--no-gpg-sign",
                "-m",
                "phase: x settled",
                "phase/x",
            ],
        );
        assert!(
            current(root),
            "the phase merge made the block stale, so main fails `regen --check` until a \
             `regen:` lands on it — #1392"
        );

        // On main the table reads through the carrier's parent. The next authored commit is a
        // checkpoint, and its count includes the merge: eight commits before the branch's end,
        // the merge, and itself.
        commit("establish: thing 8");
        let after = generate(root).unwrap();
        assert!(after.contains("| 10 | 10.0% |"), "{after}");
    }

    /// The sentence is read back as the ids between its backticks, and a block without it
    /// names nothing: the empty-history form, and every block written before #3111.
    #[test]
    fn the_sentence_names_what_the_table_reads_through() {
        assert_eq!(named_through("| `abc1234` | 2026-01-02 |\n"), None);
        assert_eq!(
            named_through("x\nRead through commit `aa` and `bb`.\ny\n"),
            Some(vec!["aa".to_string(), "bb".to_string()])
        );
        assert_eq!(named_through(&render(None, None, &[], &[])), None);
    }

    /// **#3111: the gate holds the block to the commit it names, and asks for no newer one.**
    /// A block that is behind passes, a table edited by hand does not, and a block naming a
    /// commit the history lost is stale whatever its rows say.
    #[test]
    fn the_gate_reads_through_the_commit_the_block_names() {
        use crate::git::fixture::{commit_at, git};
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        crate::git::fixture::init(root);
        let mut hour = 0;
        let mut commit = |msg: &str| {
            hour += 1;
            std::fs::write(root.join("n"), msg).unwrap();
            commit_at(root, msg, &format!("2026-01-01T{hour:02}:00:00Z"));
        };
        commit("genesis: a corpus");
        commit("establish: one thing");
        let written = generate(root).unwrap();
        commit("regen: blocks refreshed");
        assert!(current(root));

        // Behind by two checkpoints, and current: the gate cannot tell a landed commit from
        // one a merge button is about to rewrite, so it does not ask for them.
        commit("establish: two things");
        commit("establish: three things");
        assert!(current(root), "a block that is behind read as stale");
        assert_ne!(content(root, Carrier::Next).unwrap(), written);

        // A row nobody generated.
        let path = root.join(FILE);
        let honest = std::fs::read_to_string(&path).unwrap();
        std::fs::write(&path, honest.replace("| 2 | 0.0% |", "| 2 | 50.0% |")).unwrap();
        assert!(!current(root), "an edited row passed the gate");
        std::fs::write(&path, &honest).unwrap();
        assert!(current(root));

        // The table without its sentence is a block from before #3111: stale once.
        let old: String = honest
            .lines()
            .filter(|l| !l.starts_with(THROUGH))
            .map(|l| format!("{l}\n"))
            .collect();
        std::fs::write(&path, &old).unwrap();
        assert_eq!(
            held(root, &resolved(root, &["HEAD"]).unwrap()),
            Held::Nothing
        );
        assert!(
            !current(root),
            "a table that names no commit passed the gate"
        );
        std::fs::write(&path, &honest).unwrap();

        // The named commit rewritten under the block: a new id, the same rows.
        git(root, &["reset", "-q", "--hard", "HEAD~4"]);
        commit("establish: one thing");
        std::fs::write(&path, &honest).unwrap();
        commit("regen: blocks refreshed");
        let named = named_through(&honest).unwrap().remove(0);
        assert_eq!(
            held(root, &resolved(root, &["HEAD^@"]).unwrap()),
            Held::Lost(named.clone())
        );
        assert!(
            !current(root),
            "a block naming a lost commit passed the gate"
        );
        let note = lost_note(&named);
        assert!(
            note.contains("rebase or squash merge") && note.contains("yidam regen practice"),
            "{note}"
        );
    }

    /// The base branch is the remote's where the clone has one, and a table written on it
    /// reads through the carrier's parents as it always did.
    #[test]
    fn the_base_branch_is_the_remotes_before_the_local_one() {
        use crate::git::fixture::{commit, git, git_out};
        let tmp = tempfile::TempDir::new().unwrap();
        let root = tmp.path();
        crate::git::fixture::init(root);
        std::fs::write(root.join("n"), "0").unwrap();
        commit(root, "genesis: a corpus");
        let genesis = git_out(root, &["rev-parse", "HEAD"]).trim().to_string();
        let head = |root: &Path| resolved(root, &["HEAD"]).unwrap();
        assert_eq!(base_ref(root), Some(("main".into(), "main".into())));
        assert_eq!(landed(root, &head(root)), None, "on the base branch");

        git(root, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
        std::fs::write(root.join("n"), "1").unwrap();
        commit(root, "establish: unpushed");
        assert_eq!(base_ref(root), Some(("origin/main".into(), "main".into())));
        assert_eq!(landed(root, &head(root)), None, "still on the base branch");

        git(root, &["switch", "-q", "-c", "pr"]);
        assert_eq!(landed(root, &head(root)), Some(vec![genesis.clone()]));
        git(root, &["switch", "-q", "--detach"]);
        assert_eq!(landed(root, &head(root)), Some(vec![genesis]));

        // A base branch that shares no history is no base branch.
        git(root, &["switch", "-q", "--orphan", "elsewhere"]);
        std::fs::write(root.join("n"), "2").unwrap();
        commit(root, "genesis: another");
        assert_eq!(landed(root, &head(root)), None);
    }
}

/// `yidam practice`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct PracticeArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
}

impl PracticeArgs {
    /// Run `yidam practice` as these arguments ask.
    pub fn run(self) -> Result<()> {
        crate::regen::reading(|| run(self.root.as_deref()))
    }
}

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::PracticeArgs;

    #[derive(Parser)]
    struct PracticeArgsHarness {
        #[command(flatten)]
        args: PracticeArgs,
    }

    fn practice_args(argv: &[&str]) -> Result<PracticeArgs, clap::Error> {
        PracticeArgsHarness::try_parse_from(std::iter::once("practice").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn practice_declares_root_alone() {
        assert_eq!(
            crate::cmd::args::declared::<PracticeArgsHarness>(),
            [crate::cmd::args::ROOT_DECLARED]
        );
    }

    #[test]
    fn practice_bare_reads_here() {
        assert!(practice_args(&[]).unwrap().root.as_deref().is_none());
    }

    #[test]
    fn practice_root_lands_in_its_field() {
        let a = practice_args(&["--root", "there"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
    }

    #[test]
    fn practice_takes_no_format() {
        let e = practice_args(&["--format", "json"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::UnknownArgument);
    }
}
