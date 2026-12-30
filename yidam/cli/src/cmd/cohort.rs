//! `yidam cohort` — what a set of derived repositories says about the prelude they inherited.
//!
//! [`docs/post-genesis-measurement.md`](../../../../docs/post-genesis-measurement.md) is a
//! person reading three derived repositories by hand: reconstructing historical states,
//! running each repository's own binary, and assembling series in a scratch directory. It
//! found things nothing else could — that a rising orphan rate was mostly ontology shape and
//! not decay, that source classes are exactly derivable from `edges[].direction`, that a
//! status line was wrong three ways at once.
//!
//! **It is not a loop.** The difference between an eval loop and an anecdote is whether the
//! evidence can be regenerated when the prelude changes, and that document cannot be. This is
//! the same reading as a command.
//!
//! # The output is evidence about the prelude, not about any one corpus
//!
//! That framing is in the report's shape and not only in its prose: the rows are **norms**
//! and the columns are repositories. A norm that every derivation fails is a finding about
//! the norm — not five findings about five corpora — and a report organised the other way
//! round would have to be transposed by eye before it said so.
//!
//! `yidam replay` and `yidam kuten check` answer about *a* corpus and are the right
//! instruments for one. Neither can see that a rule lost everywhere.
//!
//! # Read-only, and that is what makes it safe
//!
//! The hand-run touched no working tree, against live repositories somebody was working in.
//! Every reading here is a `git log`, a `git for-each-ref`, or a walk of committed files;
//! nothing checks anything out and nothing writes. [`tests/suite/cohort.rs`] asserts it against a
//! dirty tree rather than by inspection, which is the only way that claim is worth making.
//!
//! # Two controls, or the clusters are artifacts
//!
//! **Vendored-prelude vintage.** A derived repository works from the prelude it vendored, not
//! from current upstream, so a repository whose `GRAPH.md` predates the closed vocabulary has
//! not *broken* a rule it never held. [`Vintage`] is the existing mechanism and is reused
//! rather than re-derived — `kuten check` already states the rule this follows: *a metric the
//! repository's vendored prelude could not have produced is reported as vintage and never as
//! divergence.*
//!
//! **Repository maturity.** Members are ordered by authored commit count and the count is
//! printed beside every row, which is `kuten.yml`'s own `measured.members` convention: raw
//! counts, ordered by history length, so the arithmetic between a count and a conclusion is
//! done on numbers the reader can see. No rate here is normalised by age, because the
//! `classes` slot retired from that profile is the record of what happens when one is — two
//! bands that measured how old a repository is and called it practice.
//!
//! # A negative result is a result
//!
//! Every norm is reported, including the ones that held, because *"a negative result about
//! coverage is the only durable record that coverage was checked."* A report that listed only
//! failures would be a shorter report about a different thing, and the commit vocabulary — the
//! control case that makes the whole argument legible — would vanish from it the moment it
//! started working.
//!
//! And an occasion that never arose is neither. A repository that has never run a phase cannot
//! have failed to delete its branch, so it is **unmeasurable** rather than compliant, and the
//! denominator every share is quoted over is the number of repositories the question could be
//! asked of.
//!
//! # Lettered, not named
//!
//! Most derived repositories are private or unpublished, so naming one in a report that will
//! be pasted into a public issue discloses it. Members are lettered, which is the convention
//! this repository already uses for downstream findings and the one `kuten.yml`'s member table
//! follows. `--paths` opts back in for the person who ran the command and already holds the
//! paths.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::cmd::replay::ReplayRow;
use crate::git::subjects::Subject;
use crate::kuten::{measure, Measurement, Verdict, Vintage};
use crate::paths::resolve_root;

pub mod accretion;

// ── the norms ─────────────────────────────────────────────────────────────────

/// One rule the prelude states, and where it states it.
///
/// **This list is what the instrument can read, and it is not the set of norms the prelude
/// states.** A rule written upstream tomorrow is invisible here until somebody adds a row,
/// and no discovery closes that — a norm is prose, and which sentences are rules is a
/// judgement. What *is* closed is the other direction: `statement` is quoted from `document`,
/// and `tests/suite/cohort.rs` holds every quote to the file it names. A norm edited out of the
/// prelude, or reworded, fails that test rather than quietly measuring a rule nobody states.
pub struct Norm {
    pub id: &'static str,
    /// The prelude document that states it, relative to `yidam/prelude/`.
    pub document: &'static str,
    /// The words that state it, verbatim. Held to `document` by the test suite.
    pub statement: &'static str,
    /// What is being read, in one line, for a reader who will not open the document.
    pub reads: &'static str,
}

pub const NORMS: &[Norm] = &[
    Norm {
        id: "commit-vocabulary",
        document: "GRAPH.md",
        statement: "Every commit's subject line begins `<verb>: `. The verb determines the \
                    commit's type. This list is closed",
        reads: "every authored commit leads with a verb in the closed list, counted whole \
                rather than register-scoped",
    },
    Norm {
        id: "phase-branch-deleted",
        document: "PHASES.md",
        statement: "A merged branch left behind is not a record of anything",
        reads: "no merged `phase/*` ref is still standing",
    },
    Norm {
        id: "cli-installed",
        document: "guidelines/directories.md",
        statement: "The `yidam` binary this repository runs, installed by `mise run \
                    yidam-build` from the commit `.yidam.toml` pins.",
        reads: "`.yidam/bin/yidam` exists, so the repository can run a gate against itself",
    },
    Norm {
        id: "vendored-prelude-unedited",
        document: "guidelines/directories.md",
        statement: "inherited yidam prelude; not modified in derived repos",
        reads: "no commit outside `vendor:`/`consume:`/`genesis:` touched `.yidam/.vendor/`",
    },
    Norm {
        id: "class-change-argued",
        document: "GRAPH.md",
        statement: "**argument** — why the class was wrong — belongs in `.yidam/decisions/`",
        reads: "of the commits after the root that change a class file, how many touch \
                `.yidam/decisions/` in the same commit",
    },
    // The sentence is about the command, so this row reads reach and not obedience: a
    // hand-written `migrate:` commit applied no migration and broke no rule (RFC-0080 §6).
    // A record is written once and never edited, so "touches the directory" and "adds a
    // record" are one reading, and the first is the one `--name-only` can give.
    Norm {
        id: "migration-recorded",
        document: "GRAPH.md",
        statement: "Each applied migration writes a record to `.yidam/migrations/` naming the \
                    operation",
        reads: "of the commits that lead with `migrate:` and change a class file, how many \
                touch `.yidam/migrations/` — how much restructuring went through the command",
    },
];

// ── one repository's reading ──────────────────────────────────────────────────

/// What one norm came to in one repository.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Reading {
    pub norm: &'static str,
    pub verdict: Verdict,
    /// The count behind the verdict, in the norm's own units. Present whether it held or not:
    /// `0 of 27` and `26 of 27` are the same sentence, and only one of them is a finding.
    pub evidence: String,
    /// Why git could not be asked, where it could not (#3107). The verdict is then
    /// [`Verdict::Unmeasurable`], and [`Standing::unread`] counts the member.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unread: Option<String>,
}

impl Reading {
    fn new(norm: &'static str, verdict: Verdict, evidence: impl Into<String>) -> Self {
        Self {
            norm,
            verdict,
            evidence: evidence.into(),
            unread: None,
        }
    }

    /// A norm git failed on. Not a held rule and not an occasion that never arose, because
    /// nothing here says which it would have been.
    fn unread(norm: &'static str, why: &anyhow::Error) -> Self {
        Self {
            unread: Some(why.to_string()),
            ..Self::new(norm, Verdict::Unmeasurable, "not read, because git failed")
        }
    }
}

/// The endpoints of a corpus health series, and its shape.
///
/// Endpoints rather than the series: ten full series is a document, not a report, and
/// `yidam replay` is the instrument for one corpus. What a cohort adds is whether the shape
/// is shared.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Series {
    pub rows: usize,
    pub first_date: String,
    pub first_nodes: usize,
    pub first_orphans: usize,
    pub last_date: String,
    pub last_nodes: usize,
    pub last_orphans: usize,
}

#[derive(Debug, Clone, serde::Serialize)]
pub struct Member {
    /// `A`, `B`, … assigned by history length. Never a name — see the module doc.
    pub letter: String,
    /// Only with `--paths`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The maturity control, printed beside every row rather than divided out of one.
    pub authored: usize,
    pub nodes: usize,
    pub open_questions: usize,
    pub vintage: Vintage,
    pub series: Option<Series>,
    /// `(classes behaving as declared, classes declaring)` at the last corpus commit. A
    /// measurement, never a verdict — see [`class_expectations`].
    pub declaring_classes_met: Option<(usize, usize)>,
    /// What this repository has said to the template, counted from its own history (#1469).
    pub upstream: Upstream,
    pub readings: Vec<Reading>,
}

/// Commits citing the template's tracker, and the distinct issues they cite (#1469).
///
/// **A measurement and not a norm.** `upstream.md` says *a misfit that is worth a workaround is
/// worth an issue*, which is a conditional: a repository that never met a misfit has nothing to
/// cite, and no count of zero can tell it from one that met four and said nothing. So it is
/// printed beside every member — the silence is visible in the population, which is what the
/// report was missing — and scored on none of them.
///
/// Counts only, never the issue numbers. The template's tracker is public, and a list of the
/// issues one lettered member cites is a short walk from its name.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Upstream {
    pub citing_commits: usize,
    pub issues: usize,
}

/// A path that is not a derived repository, and why. Reported rather than dropped.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Skipped {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub reason: String,
}

/// How one norm stands across the cohort.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Standing {
    pub norm: &'static str,
    pub document: &'static str,
    pub reads: &'static str,
    pub held: usize,
    pub lost: usize,
    /// Members whose vendored prelude could not have produced the rule. Never `lost`.
    pub vintage: usize,
    /// Members the question could not be asked of — the occasion never arose.
    pub unmeasurable: usize,
    /// Members git could not be asked about (#3107). In no other count here.
    pub unread: usize,
}

impl Standing {
    /// The denominator every share is quoted over: repositories the question could be asked
    /// of, never repositories read.
    pub fn occasions(&self) -> usize {
        self.held + self.lost
    }
}

#[derive(Debug, serde::Serialize)]
pub struct CohortReport {
    pub read: usize,
    pub members: Vec<Member>,
    pub skipped: Vec<Skipped>,
    pub norms: Vec<Standing>,
    /// The age-invariant candidates for `inquiry`'s retired `classes` slot, fitted from these
    /// members and replayed against their histories (#1303). A measurement, never a norm: no
    /// prelude document states an accretion rate, and a statistic gets no held/lost verdict
    /// until a band exists. Fitting that band is what this reading is for.
    pub accretion: accretion::Accretion,
}

pub struct Options {
    pub format: crate::report::Format,
    /// Print the repository paths beside the letters. Off by default: most derived
    /// repositories are private, and this report is written to be pasted somewhere.
    pub paths: bool,
}

// ── the readings ──────────────────────────────────────────────────────────────

/// Git's stdout, or why it did not answer (#3107): the subcommand and the last thing git said.
///
/// Every `None` this used to return was read as an empty answer.
fn git(root: &Path, args: &[&str]) -> Result<String> {
    let out = heard(root, args)?;
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

fn heard(root: &Path, args: &[&str]) -> Result<std::process::Output> {
    let out = crate::git::Git::new(root).args(args).output()?;
    if out.status.success() {
        return Ok(out);
    }
    Err(said(args, &out.stderr))
}

fn said(args: &[&str], stderr: &[u8]) -> anyhow::Error {
    let stderr = String::from_utf8_lossy(stderr);
    let mut lines = stderr.lines().filter(|l| !l.trim().is_empty());
    let last = lines.clone().rfind(|l| l.starts_with("fatal: "));
    let why = last.or_else(|| lines.next()).unwrap_or("no reason given");
    let call = args.first().copied().unwrap_or_default();
    anyhow::anyhow!("`git {call}` failed: {why}")
}

/// Every commit of `root`, or the reason its history cannot be counted.
///
/// The whole log and not `HEAD` alone. Every count beside a member comes from this read, and
/// one that stops at a commit git has lost used to count as a repository with no commits.
fn history(root: &Path) -> Result<Vec<Subject>, String> {
    let head = ["rev-parse", "--verify", "--quiet", "HEAD"];
    let whole = || {
        let out = crate::git::Git::new(root).args(head).output()?;
        match out.status.code() {
            Some(0) => crate::git::subjects::read_subjects(root, &[])
                .map(Ok)
                .map_err(|why| {
                    // The runner's error names the whole call first, over git's own words.
                    let why = why.root_cause().to_string();
                    let words = why.split_once(" failed: ").map_or(&*why, |(_, w)| w);
                    said(&["log"], words.as_bytes())
                }),
            // `--quiet` exits 1 where `HEAD` names no commit, and that is an answer.
            Some(1) => Ok(Err("no commits, so there is no history to read".to_string())),
            _ => Err(said(&head, &out.stderr)),
        }
    };
    whole().unwrap_or_else(|why: anyhow::Error| Err(format!("its history was not read — {why}")))
}

/// `text` with every path in it replaced, for a report that names nobody.
///
/// Git quotes the repository it refuses, the remote it could not reach and the branch it could
/// not read. The directories above `root` go first and whole, because one may hold a space.
/// After them goes any other word with a separator in it.
fn unnamed(root: &Path, text: &str) -> String {
    let canonical = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    let mut known: Vec<String> = [root, &canonical]
        .into_iter()
        .flat_map(Path::ancestors)
        .map(|p| p.display().to_string())
        .filter(|p| p.len() > 1)
        .collect();
    known.sort_by_key(|p| std::cmp::Reverse(p.len()));
    let text = known
        .iter()
        .fold(text.to_string(), |t, p| t.replace(p.as_str(), "<path>"));
    let words = text.split(' ').map(|word| {
        if word.contains(['/', '\\']) {
            "<path>"
        } else {
            word
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

/// `phase/*` refs that are merged ancestors of `HEAD`, and how many exist at all.
fn phase_refs(root: &Path) -> Result<(usize, usize)> {
    let count = |more: &[&str]| -> Result<usize> {
        let args = [
            &["for-each-ref", "--format=%(refname:short)"],
            more,
            &["refs/heads/phase/"],
        ]
        .concat();
        let out = heard(root, &args)?;
        // Git leaves out a branch whose file it cannot read, and exits zero. It says so here.
        let warned = String::from_utf8_lossy(&out.stderr);
        if warned.contains("refs/heads/phase/") {
            return Err(said(&args, &out.stderr));
        }
        let listed = String::from_utf8_lossy(&out.stdout);
        Ok(listed.lines().filter(|l| !l.is_empty()).count())
    };
    Ok((count(&[])?, count(&["--merged", "HEAD"])?))
}

/// Commits that edited the vendored prelude outside the three acts licensed to.
///
/// `vendor:` re-vendors it, `consume:` is the transient bootstrap layer, and `genesis:` puts
/// it there. Anything else is a derived repository editing the copy it was told not to —
/// which is the shape of divergence that costs the most, because the next re-vendor silently
/// reverts it.
fn vendor_edits(root: &Path) -> Result<Option<usize>> {
    let log = git(root, &["log", "--format=%s", "--", ".yidam/.vendor"])?;
    let lines: Vec<&str> = log.lines().filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() {
        return Ok(None); // no vendored prelude in this history; nothing to ask
    }
    Ok(Some(
        lines
            .iter()
            .filter(|s| {
                let verb = s.split([':', '(']).next().unwrap_or("").trim();
                !matches!(verb, "vendor" | "consume" | "genesis")
            })
            .count(),
    ))
}

/// How a history changed its classes: RFC-0080 §6.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct ClassChanges {
    /// Commits after the root, merges aside, that touch a class file.
    changed: usize,
    /// Of `changed`, those touching `.yidam/decisions/` in the same commit.
    argued: usize,
    /// Of `changed`, those leading with `migrate:`.
    migrations: usize,
    /// Of `migrations`, those touching `.yidam/migrations/` in the same commit.
    recorded: usize,
}

/// Count the commits that change a class, and how each was accompanied.
///
/// The root is left out because it *writes* the ontology and changes nothing: a `genesis:`
/// commit has no earlier class to have been wrong about. A commit with two parents is left
/// out whatever its subject, because `git log --name-only` prints no names for one and it
/// would be counted as touching nothing.
///
/// No rate is normalised by age. A member with one class change it argued and a member with
/// ninety it did not are both reported as what they are.
fn class_changes(subjects: &[Subject]) -> ClassChanges {
    let mut out = ClassChanges::default();
    for s in subjects {
        if s.parents != 1
            || !s
                .paths
                .iter()
                .any(|p| crate::cmd::lint::history::is_class(p))
        {
            continue;
        }
        out.changed += 1;
        if s.paths.iter().any(|p| p.starts_with(".yidam/decisions/")) {
            out.argued += 1;
        }
        if s.verb == "migrate" {
            out.migrations += 1;
            if s.paths.iter().any(|p| p.starts_with(".yidam/migrations/")) {
                out.recorded += 1;
            }
        }
    }
    out
}

/// Whether the prelude a member vendored states a norm, whitespace aside.
///
/// Read here and not through [`Vintage`], which answers two questions about the vocabulary
/// and is serialised into every report: a sentence-level question belongs beside the row
/// that asks it. Whitespace is collapsed because a prelude paragraph gets rewrapped, which is
/// the trap [`Vintage::read`] records.
fn vendored_states(root: &Path, norm: &Norm) -> bool {
    let collapsed = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
    std::fs::read_to_string(root.join(".yidam/.vendor/prelude").join(norm.document))
        .is_ok_and(|text| collapsed(&text).contains(&collapsed(norm.statement)))
}

/// One of the two class-change rows, from its counts.
fn class_change_reading(
    root: &Path,
    id: &'static str,
    of: usize,
    held: usize,
    none: &str,
    evidence: String,
) -> Reading {
    let norm = NORMS.iter().find(|n| n.id == id);
    let (verdict, evidence) = if !norm.is_some_and(|n| vendored_states(root, n)) {
        (
            Verdict::Vintage,
            "the vendored GRAPH.md does not hold the sentence".to_string(),
        )
    } else if of == 0 {
        (Verdict::Unmeasurable, none.to_string())
    } else {
        (verdict_of(held == of), evidence)
    };
    Reading::new(id, verdict, evidence)
}

/// Classes that declared what being pointed at means for them, and how many behave as
/// declared, at the last commit that touched the corpus.
///
/// **Reported as a measurement and never as a norm, and the first draft of this file had it
/// the other way round.** Scored as a rule — held when every declaring class has no uncited
/// instance — it read `lost` in twelve of the thirteen repositories that could be asked, and
/// the number was real. The rule was not: GRAPH.md argues the opposite two sections later, in
/// terms, and a check written against it would have been a check against the document it
/// cited.
///
/// > The measurable quantity is residence time, not level. A node uncited for five commits is
/// > a sweep in progress and entirely healthy. A node uncited for two hundred is
/// > over-collection.
///
/// So "some instance of a declaring class is uncited today" is a snapshot of a corpus
/// mid-sweep, and calling it a lost norm would have published a finding about every corpus
/// that is working. What the number is good for is the comparison it makes possible — which
/// is why it is printed beside each member rather than dropped.
fn class_expectations(series: &[ReplayRow]) -> Option<(usize, usize)> {
    let last = series.last()?;
    let declaring: Vec<_> = last
        .by_class
        .values()
        .filter_map(|c| c.meets_expectation)
        .collect();
    (!declaring.is_empty()).then(|| (declaring.iter().filter(|m| **m).count(), declaring.len()))
}

fn read_one(root: &Path, subjects: &[Subject], m: &Measurement, vintage: &Vintage) -> Vec<Reading> {
    let mut out = Vec::new();

    // Vintage-gated: a repository whose vendored GRAPH.md does not declare the list closed
    // was never told there was one to break.
    let id = "commit-vocabulary";
    out.push(if !vintage.vocabulary_is_closed {
        let evidence = if vintage.graph_present {
            "the vendored GRAPH.md does not declare the vocabulary closed"
        } else {
            "no vendored GRAPH.md to read"
        };
        Reading::new(id, Verdict::Vintage, evidence)
    } else if m.commits == 0 {
        Reading::new(id, Verdict::Unmeasurable, "no authored commits")
    } else {
        let evidence = format!(
            "{} of {} authored commits off-vocabulary, {} of them a verb wearing a scope",
            m.off_vocabulary_commits, m.commits, m.suffixed_commits
        );
        Reading::new(id, verdict_of(m.off_vocabulary_commits == 0), evidence)
    });

    // The occasion is a phase having been run, not the repository existing. Counted from the
    // commits that settle one, so a repository that ran phases and deleted every branch is
    // distinguishable from one that never ran a phase — which a ref count alone cannot do.
    let id = "phase-branch-deleted";
    out.push(match phase_refs(root) {
        Err(why) => Reading::unread(id, &why),
        Ok((0, _)) if m.phase_commits == 0 => {
            Reading::new(id, Verdict::Unmeasurable, "no phase has been settled here")
        }
        Ok((all, merged)) => {
            let evidence = format!(
                "{merged} of {all} phase/* ref(s) merged and still standing, \
                 across {} phase commit(s)",
                m.phase_commits
            );
            Reading::new(id, verdict_of(merged == 0), evidence)
        }
    });

    let installed = root.join(".yidam/bin/yidam").exists();
    let evidence = if installed {
        ".yidam/bin/yidam is present"
    } else {
        "no .yidam/bin/yidam — this repository has never run a gate against itself"
    };
    out.push(Reading::new(
        "cli-installed",
        verdict_of(installed),
        evidence,
    ));

    let id = "vendored-prelude-unedited";
    out.push(match vendor_edits(root) {
        Err(why) => Reading::unread(id, &why),
        Ok(None) => {
            let evidence = "no commit has ever touched .yidam/.vendor/";
            Reading::new(id, Verdict::Unmeasurable, evidence)
        }
        Ok(Some(n)) => {
            let evidence = format!("{n} commit(s) edited the vendored prelude outside a re-vendor");
            Reading::new(id, verdict_of(n == 0), evidence)
        }
    });

    let c = class_changes(subjects);
    out.push(class_change_reading(
        root,
        "class-change-argued",
        c.changed,
        c.argued,
        "no commit after the root has changed a class file",
        format!(
            "{} of {} commit(s) changing a class file touch .yidam/decisions/",
            c.argued, c.changed
        ),
    ));
    out.push(class_change_reading(
        root,
        "migration-recorded",
        c.migrations,
        c.recorded,
        "no `migrate:` commit has changed a class file",
        format!(
            "{} of {} `migrate:` commit(s) changing a class file touch .yidam/migrations/",
            c.recorded, c.migrations
        ),
    ));

    out
}

/// A member's corpus size at each authored commit that changed it, oldest first, ending at
/// its head.
///
/// The index is counted through `lint --commits`' reader and merge predicate, the same ones
/// [`measure`] counts `authored` with, so the head of a trajectory and the `authored` printed
/// beside the member are one number. The node counts are the replay's, so the trajectory and
/// the series above it describe one walk. Both read `git log` in the same order, and the index
/// is a commit's position among the authored commits of that log rather than a count of its
/// ancestors, because the replay applies diffs in that order too.
fn trajectory(subjects: &[Subject], rows: &[ReplayRow], authored: usize) -> Vec<accretion::Point> {
    use crate::git::subjects::is_merge;
    let mut index = std::collections::HashMap::new();
    let mut k = 0usize;
    for s in subjects.iter().rev() {
        k += usize::from(!is_merge(&s.text, s.parents));
        // The replay abbreviates its commit to seven characters, so the index is keyed at that
        // width. A collision would need two commits of one repository to share seven hex
        // characters, and the later one wins, as it would in `git rev-parse`'s ambiguity
        // error rather than silently.
        index.insert(s.hash.chars().take(7).collect::<String>(), k);
    }
    let mut points: Vec<accretion::Point> = Vec::new();
    for row in rows {
        let Some(&k) = index.get(&row.commit) else {
            continue;
        };
        match points.last_mut() {
            Some(p) if p.authored == k => p.nodes = row.nodes,
            Some(p) if p.authored > k => {}
            _ if k > 0 => points.push(accretion::Point {
                authored: k,
                nodes: row.nodes,
            }),
            _ => {}
        }
    }
    // Authored commits after the last corpus change leave the corpus where it was, and they
    // still age the repository. The head is the repository's, not the corpus's last touch.
    if let Some(last) = points.last().copied() {
        if authored > last.authored {
            points.push(accretion::Point {
                authored,
                nodes: last.nodes,
            });
        }
    }
    points
}

fn verdict_of(held: bool) -> Verdict {
    if held {
        Verdict::Conforming
    } else {
        Verdict::Divergent
    }
}

/// Member order for two labels from [`letter`]: shorter first, so `Z` precedes `AA`, which a
/// plain string comparison would put before `B`.
fn letter_order(a: &str, b: &str) -> std::cmp::Ordering {
    (a.len(), a).cmp(&(b.len(), b))
}

/// `A`, `B`, … `Z`, `AA`, `AB`. Bijective base-26, so no member is ever unlabelled.
fn letter(mut i: usize) -> String {
    let mut out = Vec::new();
    loop {
        out.push(b'A' + (i % 26) as u8);
        if i < 26 {
            break;
        }
        i = i / 26 - 1;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_else(|_| "?".into())
}

// ── the command ───────────────────────────────────────────────────────────────

pub fn collect(roots: &[PathBuf], show_paths: bool) -> CohortReport {
    let mut skipped = Vec::new();
    let mut read = Vec::new();

    for given in roots {
        let named = |p: &Path| show_paths.then(|| p.display().to_string());
        // One question, asked once. `resolve_root` walks up to the nearest `.yidam/` and, since
        // #1000, refuses a named path that has none — which is exactly a cohort member that is
        // not a derived repository. This used to ask again afterwards, and the second copy of
        // the rule is what would drift: a member skipped here is skipped for the reason the
        // resolver gives, not for a paraphrase of it kept in step by hand.
        //
        // First line only. The refusal's remaining lines are remedies addressed to a person at
        // a terminal — derive one, open BOOTSTRAP.md — and this is a row in a survey of other
        // people's repositories, where the remedy is not the reader's to apply.
        //
        // **And redacted unless `--paths` was asked for.** The refusal quotes the directory,
        // which is the whole point of it and exactly what *Lettered, not named* above forbids
        // this report from disclosing. Redacted rather than trimmed: the path can fall
        // anywhere in the sentence, and dropping the sentence would drop the reason with it.
        let root = match resolve_root(Some(given)) {
            Ok(root) => root,
            Err(e) => {
                let first = e
                    .to_string()
                    .lines()
                    .next()
                    .unwrap_or("could not be resolved")
                    .to_string();
                skipped.push(Skipped {
                    path: named(given),
                    reason: match show_paths {
                        true => first,
                        // The refusal quotes the directory as `resolve_root` read it, which
                        // is absolute for a relative path (#1967) and normalized for any path
                        // (#1975), so that spelling goes first.
                        false => first
                            .replace(
                                &crate::paths::named_root(given).display().to_string(),
                                "<path>",
                            )
                            .replace(&given.display().to_string(), "<path>"),
                    },
                });
                continue;
            }
        };
        match history(&root) {
            Ok(subjects) => read.push((root, subjects)),
            Err(reason) => skipped.push(Skipped {
                path: named(&root),
                reason: match show_paths {
                    true => reason,
                    false => unnamed(&root, &reason),
                },
            }),
        }
    }

    // Ordered by history length, and by path within a tie so two runs over one cohort letter
    // it the same way. `kuten.yml`'s member table is ordered the same way, for the same
    // reason: maturity is the first thing a reader has to hold constant.
    let mut measured: Vec<(PathBuf, Vec<Subject>, Measurement)> = read
        .into_iter()
        .map(|(r, subjects)| {
            let m = measure(&r, &subjects).whole();
            (r, subjects, m)
        })
        .collect();
    measured.sort_by(|a, b| (a.2.commits, &a.0).cmp(&(b.2.commits, &b.0)));

    let mut members = Vec::new();
    let mut trajectories = Vec::new();
    let mut out_of_vintage = Vec::new();
    for (i, (root, subjects, m)) in measured.into_iter().enumerate() {
        let vintage = Vintage::of_repo(&root);
        // The log was read above, and a tree or a node under it may still be lost. The member
        // keeps every count that does not rest on the replay (#3138).
        let (rows, unread) = match crate::cmd::replay::collect(&root) {
            Ok(rows) => (rows, None),
            Err(why) if show_paths => (Vec::new(), Some(why.to_string())),
            Err(why) => (Vec::new(), Some(unnamed(&root, &why.to_string()))),
        };
        // The vintage control, applied to the population rather than per metric. Accretion
        // has no vintage-gated verb, but `inquiry` was fitted over repositories whose vendored
        // prelude has the `phase` verb and a closed vocabulary, and a band fitted over the
        // template's earlier derivations would be fitted over a different population.
        if let Some(why) = unread {
            out_of_vintage.push(accretion::Excluded {
                letter: letter(i),
                reason: format!("its corpus was not replayed, so it has no series: {why}"),
            });
        } else if vintage.has_phase_verb && vintage.vocabulary_is_closed {
            trajectories.push(accretion::Trajectory {
                letter: letter(i),
                points: trajectory(&subjects, &rows, m.commits),
            });
        } else {
            out_of_vintage.push(accretion::Excluded {
                letter: letter(i),
                reason: "vintage: the prelude it vendored has no `phase` verb or no closed \
                         vocabulary, so it is not the population `inquiry` was fitted over"
                    .into(),
            });
        }
        let mut readings = read_one(&root, &subjects, &m, &vintage);
        if !show_paths {
            for why in readings.iter_mut().filter_map(|r| r.unread.as_mut()) {
                *why = unnamed(&root, why);
            }
        }
        let series = match (rows.first(), rows.last()) {
            (Some(f), Some(l)) => Some(Series {
                rows: rows.len(),
                first_date: f.date.clone(),
                first_nodes: f.nodes,
                first_orphans: f.orphans,
                last_date: l.date.clone(),
                last_nodes: l.nodes,
                last_orphans: l.orphans,
            }),
            _ => None,
        };
        let cited =
            crate::upstream::citations(&root, &["HEAD"], &crate::upstream::template_slug(&root));
        members.push(Member {
            declaring_classes_met: class_expectations(&rows),
            upstream: Upstream {
                citing_commits: cited.commits,
                issues: cited.issues.len(),
            },
            letter: letter(i),
            path: show_paths.then(|| root.display().to_string()),
            authored: m.commits,
            nodes: m.nodes,
            open_questions: m.open_questions,
            vintage,
            series,
            readings,
        });
    }

    let norms = NORMS
        .iter()
        .map(|n| {
            let mut s = Standing {
                norm: n.id,
                document: n.document,
                reads: n.reads,
                held: 0,
                lost: 0,
                vintage: 0,
                unmeasurable: 0,
                unread: 0,
            };
            for r in members
                .iter()
                .flat_map(|m| &m.readings)
                .filter(|r| r.norm == n.id)
            {
                match r.verdict {
                    _ if r.unread.is_some() => s.unread += 1,
                    Verdict::Conforming => s.held += 1,
                    Verdict::Divergent => s.lost += 1,
                    Verdict::Vintage => s.vintage += 1,
                    Verdict::Unmeasurable => s.unmeasurable += 1,
                }
            }
            s
        })
        .collect();

    let mut accretion = accretion::assess(&trajectories);
    accretion.excluded.extend(out_of_vintage);
    accretion
        .excluded
        .sort_by(|a, b| letter_order(&a.letter, &b.letter));

    CohortReport {
        read: members.len(),
        members,
        skipped,
        norms,
        accretion,
    }
}

/// **Exits zero, always.** A norm that lost is a question about the norm, and a command that
/// gated on it would make one repository's practice a defect in another's build — which is
/// `kuten check`'s argument and `due`'s before it.
pub fn cohort(root: Option<&std::path::Path>, roots: &[PathBuf], opts: Options) -> Result<()> {
    // Resolved before the survey, and in both formats. `--root` names this repository — the
    // prelude the cohort is evidence about, and not any member of it — but only the JSON
    // envelope ever asked for it, so in text mode the flag was accepted and never read. That
    // is the shape #918 went looking for, and #1000 is what makes a wrong one say so: this is
    // the only command in the roster that could be handed a directory holding no corpus and
    // print a survey anyway.
    //
    // `resolve_root_in`, so that an inferred root with no corpus is not noted (#2828): the
    // corpora that are read here are the members, and each is named.
    let root = crate::paths::resolve_root_in(root, &crate::env::Env::process())?;
    let report = collect(roots, opts.paths);
    if opts.format.is_json() {
        return crate::report::emit(&root, report);
    }
    println!("{}", render(&report));
    Ok(())
}

/// `yidam cohort`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct CohortArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Paths to derived repositories. The nearest `.yidam/` at or above each is
    /// the corpus, so pointing at a subdirectory works
    #[arg(required = true)]
    repos: Vec<PathBuf>,
    /// Print each repository's path beside its letter
    #[arg(long)]
    paths: bool,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl CohortArgs {
    /// Run `yidam cohort` as these arguments ask.
    pub fn run(self) -> Result<()> {
        cohort(
            self.root.as_deref(),
            &self.repos,
            Options {
                format: self.format.value,
                paths: self.paths,
            },
        )
    }
}

#[cfg(test)]
mod unread_tests {
    use super::*;

    #[test]
    fn a_reason_names_no_path_and_keeps_the_rest() {
        let root = Path::new("/home/a b/my own corpus/sub");
        for (said, unnamed_as) in [
            (
                "fatal: detected dubious ownership in repository at '/home/a b/my own corpus'",
                "fatal: detected dubious ownership in repository at '<path>'",
            ),
            (
                "fatal: bad config line 3 in file /home/a b/my own corpus/.git/config",
                "fatal: bad config line 3 in file <path>",
            ),
            (
                "fatal: unable to access 'https://example.org/a/b.git'",
                "fatal: unable to access <path>",
            ),
            (
                "fatal: could not fetch 1d73 from promisor remote",
                "fatal: could not fetch 1d73 from promisor remote",
            ),
        ] {
            assert_eq!(unnamed(root, said), unnamed_as);
        }
    }

    /// The last thing git said, and only its line: a refusal may go on to give advice.
    #[test]
    fn one_line_of_what_git_said_is_kept() {
        let told = |stderr: &str| said(&["log", "x"], stderr.as_bytes()).to_string();
        assert_eq!(
            told("fatal: first\nfatal: second\nTo add an exception, call:\n\n\tgit config\n"),
            "`git log` failed: fatal: second"
        );
        assert_eq!(told("\nerror: x\nerror: y\n"), "`git log` failed: error: x");
        assert_eq!(told(""), "`git log` failed: no reason given");
    }
}

#[cfg(test)]
mod args_tests {
    use super::CohortArgs;
    use clap::Parser;
    use std::path::PathBuf;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: CohortArgs,
    }

    fn try_parse(argv: &[&str]) -> Result<CohortArgs, clap::Error> {
        Harness::try_parse_from(std::iter::once("cohort").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn a_bare_repository_is_surveyed_lettered_and_as_text() {
        let a = try_parse(&["one"]).unwrap();
        assert_eq!(a.repos, vec![PathBuf::from("one")]);
        assert!(!a.paths);
        assert!(!a.format.value.is_json());
    }

    #[test]
    fn every_repository_is_kept_in_order_and_each_flag_lands_in_its_field() {
        let a = try_parse(&["--paths", "b", "a", "c", "--format", "json"]).unwrap();
        assert_eq!(
            a.repos,
            vec![PathBuf::from("b"), PathBuf::from("a"), PathBuf::from("c")]
        );
        assert!(a.paths);
        assert!(a.format.value.is_json());
    }

    #[test]
    fn a_survey_of_no_repository_is_refused() {
        let e = try_parse(&[]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::MissingRequiredArgument);
        let e = try_parse(&["--paths"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::MissingRequiredArgument);
    }
}

pub(crate) fn render(r: &CohortReport) -> String {
    let mut out = String::new();
    if r.read == 0 {
        out.push_str("No derived repository was read.\n");
        for (i, s) in r.skipped.iter().enumerate() {
            let _ = writeln!(
                out,
                "  {} — {}",
                s.path
                    .as_deref()
                    .map_or_else(|| format!("path {}", i + 1), str::to_string),
                s.reason
            );
        }
        return out;
    }

    let _ = writeln!(
        out,
        "{} repositor{}, lettered by authored commit count.\n",
        r.read,
        if r.read == 1 { "y" } else { "ies" }
    );
    for m in &r.members {
        let _ = write!(
            out,
            "  {:<3} {:>5} commits  {:>4} nodes  {:>4} open",
            m.letter, m.authored, m.nodes, m.open_questions
        );
        if !m.vintage.vocabulary_is_closed {
            out.push_str("   [vintage: the vocabulary it holds is not closed]");
        }
        if let Some(p) = &m.path {
            let _ = write!(out, "   {p}");
        }
        out.push('\n');
        match &m.series {
            Some(s) => {
                let _ = writeln!(
                    out,
                    "      {} → {}   orphans {} of {} → {} of {}   ({} rows)",
                    s.first_date,
                    s.last_date,
                    s.first_orphans,
                    s.first_nodes,
                    s.last_orphans,
                    s.last_nodes,
                    s.rows
                );
            }
            // Not omitted, because the omission is the finding. A corpus git does not track
            // has nodes on disk and no history to replay, so the node count above and the
            // series disagree — and one of the eighteen is exactly that: a declared
            // non-vendoring consumer whose `.yidam/corpus/` is a git-ignored projection from
            // its own exporter. A blank line here would have read as a short history.
            None => {
                let _ = writeln!(
                    out,
                    "      no series: no commit in this history touched a tracked corpus file, \
                     so the {} node(s) above are on disk and not in git",
                    m.nodes
                );
            }
        }
        // A measurement and not a verdict — see `class_expectations` for why this is not a
        // norm, and for what scoring it as one reported.
        if let Some((met, declaring)) = m.declaring_classes_met {
            let _ = writeln!(
                out,
                "      {met} of {declaring} class(es) that declare an inbound edge have every \
                 instance cited today",
            );
        }
        let _ = writeln!(
            out,
            "      {} commit(s) cite {} upstream issue(s)",
            m.upstream.citing_commits, m.upstream.issues
        );
    }
    let silent = r
        .members
        .iter()
        .filter(|m| m.upstream.citing_commits == 0)
        .count();
    let _ = writeln!(
        out,
        "\n  {silent} of {} cite no issue on the template's tracker in any commit.",
        r.members.len()
    );

    out.push_str(
        "\n  The class and upstream lines are measurements and not scores. GRAPH.md argues \
         that the\n  quantity worth reading is how long a node has been uncited and not how \
         many are today —\n  a corpus mid-sweep is doing exactly what a sweep does. And \
         upstream.md asks for an issue\n  per workaround, so a repository that never needed \
         one has nothing to cite. No norm is\n  scored on either.\n",
    );

    if !r.skipped.is_empty() {
        let _ = write!(out, "\n{} path(s) read nothing:\n", r.skipped.len());
        for s in &r.skipped {
            let _ = writeln!(
                out,
                "  {} — {}",
                s.path.as_deref().unwrap_or("a path"),
                s.reason
            );
        }
    }

    render_accretion(&mut out, &r.accretion);

    out.push_str("\nNorms — what the prelude asked for, and what its derivations did.\n\n");
    for s in &r.norms {
        let occasions = s.occasions();
        let tag = if occasions == 0 {
            "unasked".to_string()
        } else if s.lost == 0 {
            format!("held {}/{}", s.held, occasions)
        } else {
            format!("lost {}/{}", s.lost, occasions)
        };
        let _ = writeln!(out, "  [{tag:^11}] {:<26} {}", s.norm, s.document);
        let _ = writeln!(out, "                {}", s.reads);
        let mut aside = Vec::new();
        if s.vintage > 0 {
            aside.push(format!(
                "{} could not have held it — the prelude they vendored does not state it",
                s.vintage
            ));
        }
        if s.unmeasurable > 0 {
            aside.push(format!("{} never had the occasion", s.unmeasurable));
        }
        if s.unread > 0 {
            aside.push(format!("{} not read, because git failed", s.unread));
        }
        if !aside.is_empty() {
            let _ = writeln!(out, "                ({})", aside.join("; "));
        }
        // The count behind every loss, per member, and git's reason where there is no count. A verdict with no number under it is a
        // claim the reader cannot check, and a share quoted over a table nobody publishes is
        // how two of `kuten.yml`'s four bands shipped excluding their own evidence.
        for m in &r.members {
            for reading in m.readings.iter().filter(|x| x.norm == s.norm) {
                if let Some(why) = &reading.unread {
                    let _ = writeln!(out, "                  {} — not read: {why}", m.letter);
                } else if reading.verdict == Verdict::Divergent {
                    let _ = writeln!(out, "                  {} — {}", m.letter, reading.evidence);
                }
            }
        }
        out.push('\n');
    }

    // Two thresholds, and neither is a tuned number. *Every* occasion is the strongest form
    // of the claim. *More than half* is the plain statement that most of the repositories
    // which could have kept a rule did not — the reading #288 asks for, a norm three
    // derivations all fail being a finding about the norm — without a cutoff chosen to make
    // it come out a particular way. Under three occasions there is no cohort to generalise
    // from and neither sentence is said.
    let everywhere: Vec<&Standing> = r
        .norms
        .iter()
        .filter(|s| s.occasions() >= 3 && s.held == 0)
        .collect();
    let mostly: Vec<&Standing> = r
        .norms
        .iter()
        .filter(|s| s.occasions() >= 3 && s.held > 0 && s.lost * 2 > s.occasions())
        .collect();

    if everywhere.is_empty() && mostly.is_empty() {
        out.push_str(
            "No norm lost in most of the repositories the question could be asked of. That is \
             the\ndurable record that coverage was checked, and it is the only form that \
             answer can take.",
        );
        return out;
    }
    out.push_str("What this says about the prelude rather than about any corpus:\n\n");
    for s in everywhere {
        let _ = writeln!(
            out,
            "  · `{}` lost in every one of the {} repositories that could have kept it.",
            s.norm,
            s.occasions()
        );
    }
    for s in mostly {
        let _ = writeln!(
            out,
            "  · `{}` lost in {} of the {} repositories that could have kept it.",
            s.norm,
            s.lost,
            s.occasions()
        );
    }
    out.push_str(
        "\nA rule most of its derivations do not keep is a finding about the rule. It needs a \
         mechanism\nthat answers during the act, a different rule, or withdrawal — and which \
         of those is a question\nfor whoever wrote it, which is why this exits zero.",
    );
    out
}

/// The accretion section. Every candidate is printed, the survivors and the rejected alike,
/// because the result #1303 allows for is that none survives, and that result has to be
/// legible from this report alone.
fn render_accretion(out: &mut String, a: &accretion::Accretion) {
    let Some((young, old)) = a.ages else {
        // Nothing could be fitted. Still say so, and why, when there were members to fit:
        // the JSON carries the exclusions, and the text must not read as if accretion was
        // never asked about.
        if !a.excluded.is_empty() {
            out.push_str(
                "\nAccretion — the candidates RFC-0028 names for `inquiry`'s retired `classes` \
                 bands (#1303).\n  No member could be fitted, so no candidate has a band.\n\n",
            );
            for e in &a.excluded {
                let _ = writeln!(out, "  {} not fitted — {}", e.letter, e.reason);
            }
        }
        return;
    };
    let _ = write!(
        out,
        "\nAccretion — the candidates RFC-0028 names for `inquiry`'s retired `classes` bands \
         (#1303).\n  Fitted from the heads of {}, and replayed over every member's history from \
         {young} to {old}\n  authored commits. A candidate any member leaves as it ages is \
         rejected.\n\n",
        a.fitted_from.join(", ")
    );
    for c in &a.candidates {
        let tag = match c.survives {
            Some(true) => "survives",
            Some(false) => "rejected",
            None => "unfitted",
        };
        let band = c.band.map_or_else(
            || "no band".to_string(),
            |(lo, hi)| format!("{lo:.2} to {hi:.2}"),
        );
        let _ = writeln!(out, "  [{tag:^10}] {:<20} band {band}", c.id);
        let _ = writeln!(out, "               {}", c.reads);
        if !c.unfitted.is_empty() {
            let _ = writeln!(
                out,
                "               (unmeasurable at the head of {}: the history is too short)",
                c.unfitted.join(", ")
            );
        }
        for m in &c.replay {
            let exit = m
                .first_exit
                .map_or_else(String::new, |(k, v)| format!("  first at {k} ({v:.3})"));
            let rho = m
                .rho
                .map_or_else(|| "ρ —".to_string(), |r| format!("ρ {r:+.2}"));
            let _ = writeln!(
                out,
                "                 {:<3} {:>4} read {:>4} outside   {rho}{exit}",
                m.letter, m.read, m.outside
            );
        }
        out.push('\n');
    }
    for e in &a.excluded {
        let _ = writeln!(out, "  {} not fitted — {}", e.letter, e.reason);
    }
    out.push_str(
        "  ρ is Spearman's, age against value over the points read. It is not part of the \
         verdict; it is\n  what tells an exit by ageing from an exit by noise.\n",
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn commit(verb: &str, parents: usize, paths: &[&str]) -> crate::git::subjects::Subject {
        crate::git::subjects::Subject {
            hash: String::new(),
            verb: verb.to_string(),
            text: String::new(),
            parents,
            paths: paths.iter().map(|p| (*p).to_string()).collect(),
            body: String::new(),
        }
    }

    const CLASS: &str = ".yidam/corpus/gauge.ont.yml";

    #[test]
    fn a_class_change_is_counted_with_what_came_beside_it() {
        let c = class_changes(&[
            commit("revise", 1, &[CLASS]),
            commit("revise", 1, &[CLASS, ".yidam/decisions/0004-gauge.md"]),
            commit("migrate", 1, &[CLASS, ".yidam/corpus/gauge/a.yml"]),
            commit("migrate", 1, &[CLASS, ".yidam/migrations/0001-rename.yml"]),
        ]);
        assert_eq!(
            c,
            ClassChanges {
                changed: 4,
                argued: 1,
                migrations: 2,
                recorded: 1,
            }
        );
    }

    /// The root writes the ontology and a merge prints no paths. Neither changed a class.
    #[test]
    fn the_root_and_a_merge_change_no_class() {
        let c = class_changes(&[
            commit("genesis", 0, &[CLASS]),
            commit("resolve", 2, &[CLASS]),
        ]);
        assert_eq!(c, ClassChanges::default());
    }

    /// A node, a nested file that happens to end `.ont.yml`, and a decision alone are not
    /// class changes, and a `migrate:` over nodes alone is not one either.
    #[test]
    fn only_a_class_file_is_a_class_change() {
        let c = class_changes(&[
            commit("extract", 1, &[".yidam/corpus/gauge/a.yml"]),
            commit("extract", 1, &[".yidam/corpus/gauge/b.ont.yml"]),
            commit("decide", 1, &[".yidam/decisions/0001-x.md"]),
            commit(
                "migrate",
                1,
                &[".yidam/corpus/gauge/a.yml", ".yidam/migrations/1.yml"],
            ),
        ]);
        assert_eq!(c, ClassChanges::default());
    }

    fn vendoring(text: &str) -> tempfile::TempDir {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join(".yidam/.vendor/prelude");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("GRAPH.md"), text).unwrap();
        tmp
    }

    fn argued(root: &Path, of: usize, held: usize) -> Reading {
        class_change_reading(root, "class-change-argued", of, held, "none", "some".into())
    }

    /// A member whose prelude never stated the rule was not told it, however it behaved.
    #[test]
    fn a_prelude_without_the_sentence_is_vintage_and_never_lost() {
        let tmp = vendoring("# Graph\n\nNothing about arguments.\n");
        assert_eq!(argued(tmp.path(), 9, 0).verdict, Verdict::Vintage);
        let bare = tempfile::tempdir().unwrap();
        assert_eq!(argued(bare.path(), 9, 0).verdict, Verdict::Vintage);
    }

    /// The sentence rewrapped is still the sentence.
    #[test]
    fn a_rewrapped_sentence_is_read_and_the_counts_decide() {
        let tmp = vendoring(
            "The **argument** — why the class\nwas wrong — belongs in\n`.yidam/decisions/`, and\n",
        );
        let r = argued(tmp.path(), 0, 0);
        assert_eq!(
            (r.verdict, r.evidence.as_str()),
            (Verdict::Unmeasurable, "none")
        );
        assert_eq!(argued(tmp.path(), 3, 3).verdict, Verdict::Conforming);
        let r = argued(tmp.path(), 3, 2);
        assert_eq!(
            (r.verdict, r.evidence.as_str()),
            (Verdict::Divergent, "some")
        );
    }

    #[test]
    fn letters_are_assigned_without_running_out() {
        assert_eq!(letter(0), "A");
        assert_eq!(letter(25), "Z");
        assert_eq!(letter(26), "AA");
        assert_eq!(letter(27), "AB");
        // Every index gets a distinct label, which is the whole requirement.
        let all: std::collections::BTreeSet<String> = (0..1000).map(letter).collect();
        assert_eq!(all.len(), 1000);
    }

    #[test]
    fn letters_sort_in_member_order_past_z() {
        let mut labels: Vec<String> = (0..60).rev().map(letter).collect();
        labels.sort_by(|a, b| letter_order(a, b));
        assert_eq!(labels, (0..60).map(letter).collect::<Vec<_>>());
    }

    /// Every member out of vintage leaves no band to fit, and the text still names them, as
    /// the JSON does.
    #[test]
    fn a_cohort_with_nothing_fitted_still_lists_its_exclusions() {
        let mut r = report(vec![]);
        r.accretion.excluded.push(accretion::Excluded {
            letter: "A".into(),
            reason: "vintage: too old".into(),
        });
        let text = render(&r);
        assert!(text.contains("No member could be fitted"), "{text}");
        assert!(text.contains("A not fitted — vintage: too old"), "{text}");
        assert!(!render(&report(vec![])).contains("Accretion"));
    }

    fn standing(held: usize, lost: usize, vintage: usize, unmeasurable: usize) -> Standing {
        Standing {
            norm: "n",
            document: "d",
            reads: "r",
            held,
            lost,
            vintage,
            unmeasurable,
            unread: 0,
        }
    }

    /// The denominator is occasions, not repositories — the distinction the whole report
    /// turns on, because a rule nobody had the chance to break is not a rule that held.
    #[test]
    fn the_denominator_excludes_members_the_question_was_not_asked_of() {
        assert_eq!(standing(3, 2, 4, 5).occasions(), 5);
        assert_eq!(standing(0, 0, 9, 9).occasions(), 0);
    }

    fn report(norms: Vec<Standing>) -> CohortReport {
        CohortReport {
            read: 2,
            members: vec![],
            skipped: vec![],
            norms,
            accretion: accretion::assess(&[]),
        }
    }

    #[test]
    fn a_norm_that_lost_everywhere_is_named_as_a_finding_about_the_rule() {
        let text = render(&report(vec![Standing {
            norm: "phase-branch-deleted",
            ..standing(0, 5, 0, 3)
        }]));
        assert!(text.contains("lost 5/5"), "{text}");
        assert!(text.contains("lost in every one of the 5"), "{text}");
        assert!(text.contains("a finding about the rule"), "{text}");
        assert!(text.contains("3 never had the occasion"), "{text}");
    }

    /// The other threshold: most of the repositories that could have kept it did not. The
    /// first cohort run turned on exactly this case, so a report that only said something
    /// when a rule lost *everywhere* would have said nothing about a rule lost 12 of 13.
    #[test]
    fn a_norm_most_of_a_cohort_lost_is_named_too() {
        let text = render(&report(vec![Standing {
            norm: "cli-installed",
            ..standing(4, 6, 0, 0)
        }]));
        assert!(text.contains("lost 6/10"), "{text}");
        assert!(text.contains("lost in 6 of the 10"), "{text}");
    }

    /// And a rule most of a cohort *kept* is not dressed up as one they did not.
    #[test]
    fn a_norm_a_minority_lost_is_reported_without_a_finding() {
        let text = render(&report(vec![Standing {
            norm: "vendored-prelude-unedited",
            ..standing(12, 1, 0, 0)
        }]));
        assert!(text.contains("lost 1/13"), "{text}");
        assert!(text.contains("No norm lost in most"), "{text}");
    }

    /// A rule asked of exactly one repository is not evidence about the prelude.
    #[test]
    fn one_repository_losing_is_not_a_finding_about_the_norm() {
        let text = render(&report(vec![Standing {
            norm: "cli-installed",
            ..standing(0, 1, 0, 0)
        }]));
        assert!(text.contains("lost 1/1"), "{text}");
        assert!(text.contains("No norm lost in most"), "{text}");
    }
}
