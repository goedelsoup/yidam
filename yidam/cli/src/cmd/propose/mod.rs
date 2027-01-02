//! `yidam propose` — findings become a branch of proposed epistemic commits.
//!
//! Every gate this repository ships names a task and hands it to a human who may never come
//! back. `docs/post-genesis-measurement.md` measured which norms survive that handoff: the
//! commit vocabulary held across 201 commits in one derived repository because
//! `lint --commits` answers *during* the act, and orphan discipline lost in the same
//! repositories under the same prelude because nothing answers. **A proposal is reviewable in
//! a way a report is not** — it can be merged, amended, or deleted, and each of those is a
//! decision that leaves a trace.
//!
//! # What it does not do
//!
//! RFC-0020 is the argument and [`draft`] carries the rule; the short version is that
//! checking #269's four proposal rows against the code corrected three of them. The ontology
//! names a *class* and not a node, so "link it from the node that should cite it" is a choice
//! between every instance of that class — seven candidates in the eight-node worked example.
//! Nothing detects a catalog source moving, and E3's `citations::moved`, which detects the
//! nearest thing, deliberately emits a question rather than a retag. Deciding a question is
//! answered is the resolution event Article V confines to a sangha. There is no oversized-node
//! check, and a split authors nodes.
//!
//! So: **nothing merges itself, and nothing synthesizes.** Four acts, each asserting only
//! what a finding or the corpus's own declarations already assert — `open`, `withdraw`,
//! `close`, and `revise` on a class file ([`ontology`]). No instance gains an edge, no claim
//! is retagged, no node is new. [`usage`] opens a question from what callers keep asking for.
//!
//! # Why a branch and not the working tree
//!
//! [`write`] builds commits against a temporary index, so a run changes nothing a person can
//! see and is safe mid-edit. The branch is reviewed as commits and rejected by deleting it.
//!
//! # What a reviewer does with it
//!
//! [`list`] shows every open proposal, [`accept`] takes named drafts and gates the result, and
//! [`decline`] keeps a refused one from being drafted again (#2537).

pub mod accept;
mod by_hand;
mod class_files;
pub mod decline;
pub mod draft;
mod files;
pub mod list;
pub mod ontology;
mod usage;
pub(crate) mod verify;
pub mod write;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use anyhow::Result;

use crate::cmd::lint::{self, baseline};
use crate::corpus::{Corpus, DecisionRecord};
use crate::paths::{require_yidam_repo, yidam_catalog_dir, yidam_corpus_dir, yidam_decisions_dir};
use decline::{Declines, Withheld};
use draft::{Change, Closed, Live, Proposal};
use files::{Files, Found};
use verify::Kind;

pub struct Options {
    /// Draft everything and write nothing.
    pub dry_run: bool,
    /// Replace an existing `propose/<head>` rather than refusing it.
    pub force: bool,
    pub format: crate::report::Format,
}

#[derive(clap::Subcommand, Debug)]
pub enum ProposeCommand {
    /// Show every open proposal: its drafts, what each touches, and whether its base still holds
    ///
    /// One block per `propose/*` branch, whoever wrote it. Each draft is one line with its
    /// commit, verb and subject, then every path it changes. A draft the current branch
    /// already holds is marked taken, and one a decision record declined names the record.
    ///
    /// Reads only.
    List {
        #[command(flatten)]
        format: crate::cmd::FormatArg,
    },
    /// Take the named draft commits onto the current branch and run the gate over the result
    ///
    /// Either every named draft lands or the branch is left where it was, and a non-zero exit
    /// always means the second. A conflict aborts. A finding the drafts bring to the gate
    /// undoes them. A gate that was already red does not: the drafts land, and the findings
    /// still failing are listed. A draft that fixes a finding the baseline holds lands too, and
    /// the run says to bless.
    ///
    /// Refuses while `.yidam/` is uncommitted or anything is staged. An unstaged edit
    /// elsewhere is left alone. Nothing is pushed, and the proposal branch is not touched.
    Accept {
        /// Draft commits to take, as `yidam propose list` names them
        #[arg(required = true, value_name = "COMMIT")]
        commits: Vec<String>,
    },
}

/// `yidam propose`'s arguments (#1629).
//
// The subcommand is an `Option` because `yidam propose` alone is a command: it drafts.
#[derive(clap::Args, Debug)]
#[command(args_conflicts_with_subcommands = true)]
pub struct ProposeArgs {
    #[command(subcommand)]
    sub: Option<ProposeCommand>,
    /// Draft everything and write nothing
    #[arg(long)]
    dry_run: bool,
    /// Replace an existing propose/<head> branch rather than refusing it
    #[arg(long)]
    force: bool,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl ProposeArgs {
    /// Run `yidam propose` as these arguments ask.
    pub fn run(self) -> Result<()> {
        match self.sub {
            None => propose(Options {
                dry_run: self.dry_run,
                force: self.force,
                format: self.format.value,
            }),
            Some(ProposeCommand::List { format }) => {
                let root = crate::paths::working_corpus()?;
                let report = list::report(&root)?;
                crate::report::finish(&root, format.value, report, |r| {
                    println!("{}", list::render(r))
                })
            }
            Some(ProposeCommand::Accept { commits }) => {
                let root = crate::paths::working_corpus()?;
                println!("{}", accept::render(&accept::accept(&root, &commits)?));
                Ok(())
            }
        }
    }
}

#[cfg(test)]
mod args_tests {
    use super::ProposeArgs;
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: ProposeArgs,
    }

    fn parse(argv: &[&str]) -> ProposeArgs {
        Harness::try_parse_from(std::iter::once("propose").chain(argv.iter().copied()))
            .unwrap()
            .args
    }

    #[test]
    fn nothing_given_is_a_real_run_as_text() {
        let a = parse(&[]);
        assert!(!a.dry_run);
        assert!(!a.force);
        assert!(!a.format.value.is_json());
    }

    #[test]
    fn each_flag_lands_in_its_own_field() {
        let a = parse(&["--dry-run"]);
        assert!(a.dry_run && !a.force);
        let a = parse(&["--force", "--format", "json"]);
        assert!(a.force && !a.dry_run && a.format.value.is_json());
    }

    #[test]
    fn accept_needs_a_commit_and_a_drafting_flag_does_not_reach_a_subcommand() {
        let refused = |argv: &[&str]| {
            Harness::try_parse_from(std::iter::once("propose").chain(argv.iter().copied())).is_err()
        };
        assert!(refused(&["accept"]));
        assert!(refused(&["--dry-run", "accept", "abc1234"]));
        let Some(super::ProposeCommand::Accept { commits }) =
            parse(&["accept", "abc1234", "def5678"]).sub
        else {
            panic!("accept is a subcommand")
        };
        assert_eq!(commits, ["abc1234", "def5678"]);
        assert!(matches!(
            parse(&["list", "--format", "json"]).sub,
            Some(super::ProposeCommand::List { format }) if format.value.is_json()
        ));
    }
}

/// A finding this run could not draft a proposal for, and why.
///
/// Reported rather than swallowed. A finding silently not proposed about is the exact failure
/// this command exists to remove, and it would be an easy one to reintroduce here.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Skipped {
    pub check: String,
    pub node: String,
    pub reason: String,
}

#[derive(Debug, serde::Serialize)]
pub struct ProposeReport {
    pub branch: String,
    pub head: String,
    pub proposals: Vec<Drafted>,
    pub skipped: Vec<Skipped>,
    /// Absent on `--dry-run`, and on a run with nothing to propose.
    pub written: Option<write::Written>,
    /// What the corpus licensed. `null` means no withdrawal may ever be drafted here, which
    /// is every corpus that has not said otherwise.
    pub withdraw_uncited_after: Option<usize>,
    /// Drafts a decision record declined, and which record. Empty where none was.
    pub withheld: Vec<Withheld>,
    /// Nodes that must show a class lacks a declaration before one is drafted. `null` means
    /// no class change may ever be drafted here.
    pub revise_class_after: Option<usize>,
    /// Recorded calls that must hit one gap before a question is drafted for it. `null` means
    /// none is ever drafted here.
    pub open_gap_after: Option<usize>,
    /// Whether any finding fails the gate. For [`render`] alone, which must not say that none
    /// does (#2922).
    #[serde(skip)]
    pub failing: bool,
}

#[derive(Debug, serde::Serialize)]
pub struct Drafted {
    pub verb: &'static str,
    pub subject: String,
    pub check: String,
    pub node: String,
    /// The finding's own words, which the commit body quotes. Carried into the report so a
    /// consumer can check the carriage rule for itself rather than trusting that it held.
    pub detail: String,
    pub paths: Vec<String>,
}

/// Read a repo-relative path, or empty.
fn read(root: &Path, rel: &str) -> String {
    std::fs::read_to_string(root.join(rel)).unwrap_or_default()
}

/// The proposals a run has drafted so far, and the text each leaves behind.
///
/// A commit writes whole files and the commits stack, so a draft made from the text on disk
/// takes back out whatever an earlier commit put in that file. Every draft therefore reads
/// through [`Drafts::text`] and lands through [`Drafts::push`].
struct Drafts<'a> {
    root: &'a Path,
    proposals: Vec<Proposal>,
    skipped: Vec<Skipped>,
    /// What the last proposal on each path wrote there.
    left: BTreeMap<String, String>,
    declines: Declines,
    withheld: Vec<Withheld>,
    /// Whether any finding fails the gate.
    failing: bool,
}

impl<'a> Drafts<'a> {
    fn new(root: &'a Path, decisions: &[DecisionRecord]) -> Self {
        let mut skipped = Vec::new();
        let declines = Declines::read(decisions, &mut skipped);
        Self {
            root,
            proposals: Vec::new(),
            skipped,
            left: BTreeMap::new(),
            declines,
            withheld: Vec::new(),
            failing: false,
        }
    }

    /// Whether a record declined a draft about `check`'s finding on `node`, noting it once.
    fn declined(&mut self, check: &str, node: &str) -> bool {
        let Some(w) = self.declines.withhold(node, check) else {
            return false;
        };
        self.withhold(w);
        true
    }

    fn withhold(&mut self, w: Withheld) {
        if !self.withheld.contains(&w) {
            self.withheld.push(w);
        }
    }

    /// `rel` as the last proposal on it left it, or as it is on disk where none has.
    fn text(&self, rel: &str) -> String {
        self.left
            .get(rel)
            .cloned()
            .unwrap_or_else(|| read(self.root, rel))
    }

    /// Take `p`, or report it as skipped where it does not carry its finding. Whether it was
    /// taken.
    ///
    /// The carriage rule, enforced rather than assumed. No drafter should be able to produce
    /// a proposal that fails it, which is exactly why the check is here: the failure it
    /// guards against is a future edit to a message template, and that edit will not think of
    /// itself as a constitutional change. It is asked before the next draft builds on this
    /// one, so a refused proposal leaves nothing behind in the text.
    fn push(&mut self, p: Proposal) -> bool {
        if !p.carries() {
            self.skip(
                &p.check,
                &p.node,
                "the drafted message does not quote the finding, so it would assert something \
                 the finding did not — refusing to draft it",
            );
            return false;
        }
        for change in &p.changes {
            match change {
                Change::Write { path, content } => self.left.insert(path.clone(), content.clone()),
                Change::Remove { path } => self.left.insert(path.clone(), String::new()),
            };
        }
        self.proposals.push(p);
        true
    }

    /// List a finding with no draft. Once, where two findings of a check on one file would say
    /// the same.
    fn skip(&mut self, check: &str, node: &str, reason: impl Into<String>) {
        let row = Skipped {
            check: check.into(),
            node: node.into(),
            reason: reason.into(),
        };
        if !self.skipped.contains(&row) {
            self.skipped.push(row);
        }
    }
}

fn rel(root: &Path, p: &Path) -> String {
    crate::paths::slash(p.strip_prefix(root).unwrap_or(p))
}

/// The findings the gate is failing on right now.
///
/// Introduced *and* expired, because both fail the gate and both are somebody's outstanding
/// work. They are different events — one is what this change did, the other is what the
/// repository agreed to deal with and has not — but a proposal carries the finding either
/// way, and the finding is the same.
///
/// The baseline is asked by the names `lint` gives, and each finding is held under its file.
fn gating(root: &Path, checks: &[lint::model::Check], files: &Files) -> Result<Live> {
    let d = baseline::gate(root, checks)?.diff;
    // A dated finding's words count the commits since.
    let dated = |id: &str| checks.iter().any(|c| c.id == id && c.escalation_eligible);
    let mut out = Live::default();
    for i in &d.introduced {
        out.insert(
            &i.check,
            files.or_name(&i.node),
            (&i.detail, &i.subject),
            dated(&i.check),
        );
    }
    for e in &d.expired {
        out.insert(
            &e.check,
            files.or_name(&e.node),
            (&e.detail, &e.subject),
            dated(&e.check),
        );
    }
    for c in checks {
        for u in &c.undecided {
            out.leave(c.id, files.or_name(&u.node), u);
        }
    }
    Ok(out)
}

/// The check on a source record past the `ttl_days` its corpus declared.
const EXPIRED_SOURCE: &str = "catalog-expired";

/// Every finding `lint` has at `root`.
fn checks(root: &Path) -> Result<Vec<lint::model::Check>> {
    // `lint`'s own refusal, before its checks (#2007). They read a `tonpa.toml` or `tonpa.lock`
    // that does not load as no dependencies, and a proposal drafted from that says a
    // dependency on disk is not installed.
    lint::refuse_unloadable(root, &crate::config::Config::at(root))?;
    Ok(lint::run_checks(
        root,
        &lint::Options {
            warn_only: true,
            explain: false,
            commits: false,
            range: None,
            bless: false,
            init_baseline: false,
            fix: false,
            dry_run: false,
            resolve: false,
            format: crate::annotate::GateFormat::Text,
            history: Default::default(),
        },
    ))
}

/// The questions an earlier release wrote into `text` as paragraphs. They went into a node's
/// `description:` or an entry's body. A decision record has neither, so what reads as one there
/// is a person's words about this command.
fn paragraphs(kind: Kind, text: &str) -> Vec<draft::Marked> {
    match kind {
        Kind::Decision => Vec::new(),
        _ => draft::marked(text),
    }
}

/// Draft every proposal this run has, in commit order.
///
/// Withdrawals first: a node being proposed for deletion must not also be asked a question,
/// and ordering the verbs is how that is arranged rather than by a special case.
fn plan<'a>(
    root: &'a Path,
    found: &Found,
    threshold: Option<usize>,
    head: &str,
    decisions: &[DecisionRecord],
) -> Drafts<'a> {
    let Found { checks, files, .. } = found;
    // What `close:` measures against: everything still true, however it became true.
    let mut live = found.live.clone();
    let failing = !live.is_empty();

    // Findings that are live but do not gate, because the corpus licensed being asked about
    // them rather than the gate deciding. Today that is one check: an expired source record,
    // licensed by the `ttl_days` this corpus declared — the same shape as
    // `withdraw_uncited_after` licensing a deletion. Severity is not the licence; a
    // declaration is.
    for c in checks.iter().filter(|c| c.id == EXPIRED_SOURCE) {
        for v in &c.violations {
            // Its words count the days.
            live.insert(c.id, &v.node, (&v.detail, &v.subject()), true);
        }
    }
    // The files the close pass below reads. A class file is not one of them.
    let closable: BTreeSet<String> = crate::walk::walk_corpus_instances(&yidam_corpus_dir(root))
        .into_iter()
        .chain(crate::walk::walk_md_files(&yidam_catalog_dir(root)))
        .chain(crate::walk::walk_decision_files(&yidam_decisions_dir(root)))
        .map(|path| rel(root, &path))
        .filter(|path| files.holds(path))
        .collect();
    let mut drafts = Drafts::new(root, decisions);
    drafts.failing = failing;
    drafts.declines.locate(files);

    // ── withdraw ────────────────────────────────────────────────────────────
    let mut withdrawn: BTreeSet<String> = BTreeSet::new();
    if let Some(limit) = threshold {
        for e in draft::uncited(checks) {
            let Some(p) = draft::withdraw_proposal(head, &e, limit) else {
                continue;
            };
            if !files.holds(&e.node) {
                drafts.skip(&e.check, &e.node, files::NO_FILE);
                continue;
            }
            if drafts.declined(&e.check, &e.node) {
                continue;
            }
            withdrawn.insert(e.node.clone());
            drafts.push(p);
        }
    }

    // ── open ────────────────────────────────────────────────────────────────
    //
    // Skipping a node already carrying this check's question is what makes a re-run at a
    // later HEAD additive rather than a second copy of everything still outstanding. One
    // question for each check on a node, about the first finding that is live. A question about
    // a finding that is not live does not count where the close pass below retires it (#2883).
    //
    // One pass over the gating findings and the licensed ones, because both can land on one
    // catalog entry and the commits on a file have to be drafted in the order they are made.
    for e in draft::eligible(checks, &live) {
        if withdrawn.contains(&e.node) {
            continue;
        }
        if !files.holds(&e.node) {
            drafts.skip(&e.check, &e.node, files::NO_FILE);
            continue;
        }
        let Some(kind) = Kind::of(&e.node) else {
            drafts.skip(&e.check, &e.node, files::NO_KIND);
            continue;
        };
        let text = drafts.text(&e.node);
        // Records first, legacy paragraphs beside them: a corpus mid-migration carries both,
        // and a question already asked in either form must not be asked again.
        let retired = closable.contains(&e.node);
        if !retired {
            if let Some(reason) = draft::asked_of_another(&live, &e, &read(root, &e.node)) {
                // One row for the check and the file, about the first finding with no question.
                let said = |s: &Skipped| s.check == e.check && s.node == e.node;
                if !drafts.skipped.iter().any(said) {
                    drafts.skip(&e.check, &e.node, reason);
                }
                continue;
            }
        }
        if crate::findings::parse(&text)
            .iter()
            .any(|f| f.check == e.check && (!retired || live.holds_record(&e.node, f)))
            || paragraphs(kind, &text)
                .iter()
                .any(|m| m.check == e.check && (!retired || live.holds_paragraph(&e.node, m)))
        {
            continue;
        }
        if drafts.declined(&e.check, &e.node) {
            continue;
        }
        // The writer renders the block whole, so a draft would take out every record in it.
        if crate::findings::parse_reporting(&text).1.is_some() {
            drafts.skip(
                &e.check,
                &e.node,
                "its `yidam:` block does not read as findings, and writing a record there would \
                 lose what it holds. Repair the block first",
            );
            continue;
        }
        let asked = || crate::findings::Finding::open(&e.check, &e.detail, head);
        let (drafted, refusal) = if kind == Kind::Decision
            && by_hand::add(&text, &asked()).is_none()
        {
            (
                None,
                "a question written into this decision record would change something else in it, or \
                 would not be read back. A person wrote in its `yidam:` block, or it has no YAML \
                 the record could be written into",
            )
        } else if e.check == EXPIRED_SOURCE {
            (
                draft::open_source_proposal(head, &e, &text),
                "it has no closing frontmatter fence, so the record cannot be written where a \
                 reader would find it",
            )
        } else {
            (
                draft::open_proposal(head, &e, &text),
                "it already carries this finding, or has no YAML the record could be written \
                 into",
            )
        };
        match drafted {
            Some(p) => {
                drafts.push(p);
            }
            None => drafts.skip(&e.check, &e.node, refusal),
        }
    }

    // ── close ───────────────────────────────────────────────────────────────
    //
    // Every paragraph this command wrote whose finding is no longer gating, which includes one
    // the baseline now forgives. [`Closed`] has why, and the commit says which. Read from the
    // corpus rather than from the run's proposals, because a question opened at an earlier
    // HEAD is exactly the one that needs retiring.
    let asked: BTreeSet<&str> = checks.iter().map(|c| c.id).collect();
    for node in closable {
        if withdrawn.contains(&node) {
            continue;
        }
        let Some(kind) = Kind::of(&node) else {
            continue;
        };
        // Records, by id. A question whose prose an author rewrote is still closable, which
        // is the failure the marker could not survive.
        //
        // A check this run did not ask says nothing of its findings either way, so its record
        // stands (#2862), and so does one about what the check could not decide here (#3354). The typed calculator checks are in some builds and not in others. So
        // does the record of a check no build knows, and a reader's doubt, whose check is no
        // `lint` id (RFC-0088 §3). Removing one of those is a person's, as in a class file.
        for f in crate::findings::parse(&drafts.text(&node)) {
            if !asked.contains(f.check.as_str()) || live.holds_record(&node, &f) {
                continue;
            }
            // In a decision record a standing other than `open` is one a person gave it.
            if kind == Kind::Decision && !f.is_open() {
                continue;
            }
            if drafts.declined(&f.check, &node) {
                continue;
            }
            if kind == Kind::Decision && by_hand::remove(&drafts.text(&node), &f).is_none() {
                drafts.skip(&f.check, &node, by_hand::is_a_persons(&f.id));
                continue;
            }
            let why = Closed::of_record(checks, &live, &node, &f);
            if let Some(p) = draft::close_record_proposal(&node, &drafts.text(&node), &f, why) {
                drafts.push(p);
            }
        }
        // Legacy paragraphs, for a corpus carrying questions an earlier release wrote.
        // Re-read after each removal: a second marked paragraph's line numbers move when the
        // first one goes.
        loop {
            let text = drafts.text(&node);
            let Some(m) = paragraphs(kind, &text).into_iter().find(|m| {
                asked.contains(m.check.as_str())
                    && !live.holds_paragraph(&node, m)
                    && !drafts.declined(&m.check, &node)
            }) else {
                break;
            };
            let why = Closed::of_paragraph(checks, &live, &node, &m);
            if !drafts.push(draft::close_proposal(&node, &text, &m, why)) {
                break;
            }
        }
    }

    // Stable, and by verb and node only: each proposal on a file holds the text the one
    // before it left, so two on one node must keep the order they were drafted in.
    drafts
        .proposals
        .sort_by(|a, b| (a.verb, &a.node).cmp(&(b.verb, &b.node)));
    drafts
}

pub fn propose(opts: Options) -> Result<()> {
    let root = crate::paths::working_corpus()?;
    let report = run(&root, &opts)?;

    crate::report::finish(&root, opts.format, report, |r| {
        println!("{}", render(r, opts.dry_run))
    })
}

/// Draft — and unless `--dry-run`, write — against the corpus at `root`.
///
/// **Split out so a caller that already knows its corpus can say so.** [`propose`] resolved
/// the root from the working directory, which is the only answer a person at a terminal
/// needs; an MCP server is a subprocess whose working directory is whatever its client
/// happened to use, and `serve --root` exists because of that (#421). The two would have
/// disagreed on any server started outside its corpus — the server serving one repository and
/// its `propose` tool writing a branch into another.
///
/// It returns the report rather than printing it, because the second caller renders JSON into
/// a tool result rather than to stdout.
pub(crate) fn run(root: &Path, opts: &Options) -> Result<ProposeReport> {
    let Planned {
        mut report,
        proposals,
        ..
    } = planned(root)?;
    if !opts.dry_run && !proposals.is_empty() {
        write::require_room(root, &report.branch)?;
        report.written = Some(write::write(root, &proposals, opts.force)?);
    }
    Ok(report)
}

/// What a run at `root` would write, and nothing written.
pub(crate) struct Planned {
    /// The report of a dry run.
    pub report: ProposeReport,
    pub proposals: Vec<Proposal>,
    /// The commit they were drafted at, in full.
    pub base: String,
}

/// Draft against the corpus at `root`. The half of [`run`] that a server which writes no
/// branch shares with one that does (#429).
pub(crate) fn planned(root: &Path) -> Result<Planned> {
    crate::projection::refuse_if_projection(root, "propose")?;
    require_yidam_repo(root)?;
    write::require_committed_corpus(root)?;

    let (base, head) = write::head(root)?;
    let config = crate::config::Config::at(root);
    let cfg = config.strict()?;
    let found = Found::read(root, checks(root)?)?;
    let corpus = Corpus::open(root);
    let mut drafts = plan(
        root,
        &found,
        cfg.propose.withdraw_uncited_after,
        &head,
        corpus.decisions(),
    );
    // Read only where licensed, so a fold this binary cannot read stops nobody else.
    let folded = match cfg.propose.open_gap_after {
        Some(_) => crate::cmd::record::fold::load(root)?,
        None => None,
    };
    usage::questions(
        &corpus,
        folded.as_ref().map(|f| &f.tally),
        cfg.propose.open_gap_after,
        &head,
        &mut drafts,
    );
    // After every `open:`, since each draft on a file holds the text the one before it left.
    class_files::closes(&corpus, &found.checks, &mut drafts);
    // Last, as `revise:` sorts last: a class file may already hold an `open:` drafted above.
    ontology::candidates(&corpus, cfg.propose.revise_class_after, &mut drafts);
    let Drafts {
        proposals,
        mut skipped,
        declines,
        withheld,
        failing,
        ..
    } = drafts;
    skipped.extend(declines.unmatched(&withheld));

    let report = ProposeReport {
        branch: write::branch_for(&head),
        head: head.clone(),
        proposals: proposals
            .iter()
            .map(|p| Drafted {
                verb: p.verb.as_str(),
                subject: p.subject.clone(),
                check: p.check.clone(),
                node: p.node.clone(),
                detail: p.detail.clone(),
                paths: p.changes.iter().map(|c| c.path().to_string()).collect(),
            })
            .collect(),
        skipped,
        written: None,
        withdraw_uncited_after: cfg.propose.withdraw_uncited_after,
        withheld,
        revise_class_after: cfg.propose.revise_class_after,
        open_gap_after: cfg.propose.open_gap_after,
        failing,
    };
    Ok(Planned {
        report,
        proposals,
        base,
    })
}

/// What was seen and not drafted: the rows no commit could be made for, and what a record
/// declined.
fn undrafted(r: &ProposeReport) -> String {
    let mut out = String::new();
    if !r.skipped.is_empty() {
        let _ = write!(out, "\n{} finding(s) with no proposal:\n", r.skipped.len());
        for s in &r.skipped {
            let _ = writeln!(out, "    [{}] {} — {}", s.check, s.node, s.reason);
        }
    }
    if !r.withheld.is_empty() {
        let _ = write!(
            out,
            "\n{} draft(s) declined on the record:\n",
            r.withheld.len()
        );
        for w in &r.withheld {
            let _ = writeln!(out, "    {} — `{}`, by {}", w.node, w.declined, w.record);
        }
    }
    out
}

/// The text report.
///
/// The closing sentences are not optional. The failure mode of a command that writes
/// epistemic commits is a reader who assumes they landed — the same reason
/// `render_movements` prints *nothing was changed, and no claim was re-tagged* rather than a
/// count that reads as a verdict.
fn render(r: &ProposeReport, dry_run: bool) -> String {
    if r.proposals.is_empty() {
        let mut out = if !r.withheld.is_empty() {
            "Nothing to propose: what this run would draft is declined on the record.".to_string()
        } else if r.failing {
            "Nothing to propose. The gate is failing, and each finding that fails it is on a file \
             that already holds a question of its check, or is listed here with the reason."
                .to_string()
        } else {
            "Nothing to propose: no finding is failing the gate.".to_string()
        };
        let notes = undrafted(r);
        if !notes.is_empty() {
            let _ = write!(out, "\n{}", notes.trim_end());
        }
        if r.withdraw_uncited_after.is_none() {
            out.push_str(
                "\n\n`[propose] withdraw_uncited_after` is not declared, so no withdrawal is \
                 ever drafted here. That is the default, and turning it on is a decision \
                 about this corpus.",
            );
        }
        if r.revise_class_after.is_none() {
            out.push_str(
                "\n\n`[propose] revise_class_after` is not declared, so no class change is \
                 ever drafted here. `yidam fit` reports what one would be drafted from.",
            );
        }
        if r.open_gap_after.is_none() {
            out.push_str(
                "\n\n`[propose] open_gap_after` is not declared, so no question is ever drafted \
                 here from what callers asked for. `yidam fit` reports that too.",
            );
        }
        return out;
    }

    let mut out = String::new();
    let mut current = String::new();
    for p in &r.proposals {
        if p.node != current {
            let _ = write!(out, "\n  {}\n", p.node);
            current = p.node.clone();
        }
        let _ = writeln!(out, "    {}: {}", p.verb, p.subject);
    }

    out.push_str(&undrafted(r));

    let head = match (&r.written, dry_run) {
        (Some(w), _) => format!(
            "{} proposal(s) on {} — nothing was merged, and no claim was re-tagged.",
            w.commits.len(),
            w.branch
        ),
        (None, true) => format!(
            "{} proposal(s) drafted and not written — this is --dry-run.",
            r.proposals.len()
        ),
        (None, false) => format!("{} proposal(s).", r.proposals.len()),
    };

    let tail = match (&r.written, dry_run) {
        (Some(w), _) => format!(
            "\nReview them as commits: `git log --reverse HEAD..{}`.\nTake the ones you want: \
             `yidam propose accept <commit>...`.\nReject them by deleting the branch: `git \
             branch -D {}`.\nA rejected draft comes back at the next HEAD unless a decision \
             record names its node and\nfinding under `declines:`.\n",
            w.branch, w.branch
        ),
        _ => format!(
            "\nRe-run without --dry-run to write them to `{}`.\n",
            r.branch
        ),
    };

    format!("{head}\n{out}{tail}")
}

/// Every `check` a proposal can carry that is not a `lint` id.
pub(crate) fn own_checks() -> Vec<String> {
    let rows = ontology::ROWS.iter().map(|r| r.to_string());
    rows.chain(usage::checks()).collect()
}

#[cfg(test)]
mod tests;
