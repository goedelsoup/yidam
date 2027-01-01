//! `yidam cycle` — where this repository is in its loop, and what the next act is.
//!
//! Four surfaces already answer a quarter of this question each. `due` says what is owed,
//! `phases` says what is in flight, `lint` and `graph-check` say what is blocked. A person
//! opening a session runs none of them, or runs one, and the loop has no object: nothing in
//! this repository ever said *here is where you are, and here is what to do next*.
//!
//! So this composes rather than computes. Every number below is read from the command that
//! already owns it — [`crate::cmd::due::read_clocks`], [`crate::cmd::phases::collect_phases`],
//! [`crate::cmd::lint::run_checks`] against the baseline ratchet,
//! [`crate::corpus::graph_check::graph_check_data`], and — for the manifest's steps —
//! [`crate::cmd::run::plan_and_write`] as a dry run, which is `yidam run --dry-run`'s reader. **Nothing here re-derives a fact a sibling
//! surface publishes**, which is `due`'s own rule about `phases` (`status` reported 26 active
//! phases against a true count of 1 for exactly as long as the classification lived in two
//! places), applied one level out over four surfaces instead of one.
//!
//! # It exits zero however much is owed
//!
//! `due`'s precedent, and its reasoning: a corpus that is owed is not a corpus that is
//! broken. `--strict` exits nonzero, for a scheduled job that wants a signal — and it signals
//! on the union of what this report composes, so it covers being *blocked* as well as being
//! owed. Those are different facts and the summary says which is which; a scheduled job
//! wanting one signal off this report should get one that does not go quiet because the half
//! that fired was the other one.
//!
//! # There is no declared phase order, and the "next" half says so rather than inventing one
//!
//! #576 specifies the fourth half as *"the kuten's declared phase order (what is next)"*.
//! **No kuten declares an order.** `kuten.yml`'s `phases` slot is
//! `{types: [...], commit_share: {low, high}}` — [`crate::kuten::Phases`] — and `types` is a
//! set of four names with a band beside it; nothing in the profile, the model, or
//! `PHASES.md`'s prose reads them as a sequence, and no consumer orders them. The shipped
//! `inquiry` profile is the only profile there is.
//!
//! Two things follow, and both are stated in the report rather than only here:
//!
//! - **The ranking below is this command's, not the kuten's.** Blocked before owed before in
//!   flight, because a blocked corpus cannot land what discharging a clock would produce, and
//!   a clock that is owed is a thing to do where a phase in flight is a thing already being
//!   done. That is an argument, and it is reversible; what it is not is a declaration read
//!   off a profile, and a report implying otherwise would be citing a field that does not
//!   exist.
//! - **What the kuten does declare is named, and named as what it is** — the phase *types* a
//!   phase opened now would be named from, and the kind of question this practice presses
//!   toward ([RFC-0028 §5](../../../../docs/rfcs/0028-kuten-layer.md): *"`cycle` (A4) may name
//!   it as a next act, and nothing writes"*). A repository holding no kuten is told that half
//!   needs a declaration, and still gets the other three.
//!
//! # It is not an MCP tool, and that is #576's whole argument
//!
//! RFC-0005 froze thirteen tool names and every one reads. A cycle report shipped as a
//! fourteenth would be *"a fourteenth read-only tool telling an agent what to do next while
//! it still cannot act"*. RFC-0029 §2.3 decides that `cycle` joins the `act` tier, coined with
//! `propose` under #474 — one frozen-contract event rather than two, and `cycle` never exists
//! as a read-only tool at any point. Nothing in this module reaches `cmd/serve`.
//!
//! # It authors nothing
//!
//! RFC-0026's invariant does not have to be argued for here: this command drafts no commit and
//! touches no file a commit could carry. It reports. The one file it can write is `--record`'s
//! round record under `.yidam/loop/`, which ignores itself and is local loop state rather than
//! provenance — see [`round`]. Without `--record` it opens no file for writing at all.
//!
//! `cycle settle` writes no file either. It commits one entry to the ledger of acts, a branch
//! that shares no history with this one, and leaves the checkout alone — see [`acts`].

use anyhow::Result;
use std::fmt::Write as _;
use std::path::Path;

use crate::capabilities::MANIFEST;
use crate::cmd::due::{Actor, Clock, State};
use crate::cmd::lint::baseline::Argument;
use crate::cmd::run::{plan_and_write, Freshness};
use crate::paths::require_yidam_repo;

pub mod acts;
pub(crate) mod limit;
pub mod round;
pub mod session;

use round::{Finding, Half, Round, SinceLast, Unread};

/// One inquiry ref in flight.
///
/// A projection of [`crate::cmd::phases::PhaseRow`] rather than the row itself: `phases`
/// answers *what refs exist and what state is each in*, and this half of the report is about
/// the ones that are unsettled. Carrying the whole row would put `settled` and `position`
/// rows into a list headed "in flight", which is the conflation `state` became a column to
/// undo.
#[derive(Debug, Clone, serde::Serialize)]
pub struct InFlight {
    pub name: String,
    pub ref_name: String,
    pub owner: String,
    pub started: String,
    pub commits: usize,
}

/// What blocks where no check's id says it: a baseline that does not parse, one whose argument
/// is not recorded, and any `graph-check` finding.
const BASELINE: &str = "baseline";
const EXPIRE_RECORD: &str = "expire_record";
const GRAPH: &str = "graph";
pub(crate) const OWN_CHECKS: [&str; 3] = [BASELINE, EXPIRE_RECORD, GRAPH];

/// One thing that would fail a gate today.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Blocked {
    /// Which gate says so — `lint` or `graph-check`. A consumer keys on this.
    pub gate: &'static str,
    /// The check or condition, as that gate names it.
    pub check: String,
    /// The node or file, repo-relative, where there is one.
    pub node: Option<String>,
    pub detail: String,
    /// What discharges it.
    pub remedy: String,
}

/// Where a next act came from.
///
/// The value is the *half of this report* that produced the act, which
/// is what a reader needs to know to argue with the ranking — not a severity, and not a
/// priority number, because this command's ordering is an argument rather than a measurement
/// and a number would present it as the second thing.
///
/// **Spelled by [`Source::name`], not by a serde rename rule.** This enum used
/// `rename_all = "lowercase"`, which turns `InFlight` into `"inflight"`, while
/// `report.schema.json` declares `"in_flight"` (the same spelling as the report's own `in_flight`
/// half). So a validating consumer rejected every `cycle` report that had a phase in flight. No
/// golden could see it, because the fixture has nothing in flight. The tests here compared Rust
/// variants, so they could not see it either. [`CYCLE_SOURCES`] is now the roster
/// the schema is held to, in both directions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Blocked,
    Owed,
    InFlight,
    Practice,
}

impl serde::Serialize for Source {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.name())
    }
}

/// Every `next[].source` a report can carry: the roster that
/// `properties.next.items.properties.source.enum` is compared against.
///
/// Built by walking a successor `match` with no wildcard arm, so a fifth variant is a compile
/// error here and the fixed `[_; 4]` width fails to evaluate. This is the same construction as
/// `COMMIT_KINDS`. An array literal would have been a second copy of the vocabulary.
pub const CYCLE_SOURCES: [&str; 4] = {
    let mut out = [""; 4];
    let mut cur = Some(Source::Blocked);
    let mut i = 0;
    while let Some(k) = cur {
        out[i] = k.name();
        cur = match k {
            Source::Blocked => Some(Source::Owed),
            Source::Owed => Some(Source::InFlight),
            Source::InFlight => Some(Source::Practice),
            Source::Practice => None,
        };
        i += 1;
    }
    out
};

impl Source {
    /// The value a report carries. Snake case, because the schema and the `in_flight` half both
    /// spell it that way.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Blocked => "blocked",
            Self::Owed => "owed",
            Self::InFlight => "in_flight",
            Self::Practice => "practice",
        }
    }

    fn heading(self) -> &'static str {
        match self {
            Self::Blocked => "blocked",
            Self::Owed => "owed",
            Self::InFlight => "in flight",
            Self::Practice => "practice",
        }
    }
}

/// One act the report names, with where it came from and why.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Act {
    pub source: Source,
    /// The command or act, as a reader would run or perform it.
    pub act: String,
    /// What makes it the thing to do — the finding, clock or declaration behind it.
    pub why: String,
    /// `kind`, and `argv` on a tool act: what a loop switches on, where [`Self::act`] is what a
    /// reader is told (#1442). An owed clock's is `due`'s, copied — not re-derived here.
    #[serde(flatten)]
    pub actor: Actor,
    /// What the act is about: the nodes a finding names, the ref in flight, the steps a run
    /// would invoke, the nodes a clock lists. Empty when the act is about the corpus as a whole.
    pub targets: Vec<String>,
}

/// What this corpus declared its work is aimed at.
///
/// Read from the kuten, and it carries no order because no profile declares one — see this
/// module's header. [`Self::undeclared`] is the sentence #576's definition of done asks for:
/// a repository holding no kuten gets the other three halves and is told this one needs a
/// declaration.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Practice {
    pub kuten: Option<String>,
    pub revision: Option<u32>,
    /// The phase types the profile declares. **A set, not a sequence.**
    pub phase_types: Vec<String>,
    /// The kind of question this practice presses toward — `epistemic`, or `coverage`, which
    /// is reserved and unimplemented.
    pub question_pressure: Option<String>,
    /// Why this half is short, when it is. `None` when a kuten is held and read.
    pub undeclared: Option<String>,
}

impl Practice {
    /// Read the declaration and the profile it names.
    ///
    /// Three ways this half can be short, and they are different facts rather than one
    /// absence: no decision record at all (the supported no-kuten state, which every
    /// repository is in today), a record naming a profile this repository does not hold (a
    /// re-vendor that did not happen), and a record or profile that did not parse. The last
    /// is an error a person should see and is reported as its own sentence rather than
    /// silently becoming the first.
    fn read(root: &Path) -> Self {
        let declaration = match crate::kuten::read_declaration(root) {
            Ok(d) => d,
            Err(e) => {
                return Self {
                    undeclared: Some(format!("this repository's kuten record is unreadable: {e}")),
                    ..Default::default()
                }
            }
        };
        let Some(declaration) = declaration else {
            return Self {
                undeclared: Some(
                    "this repository holds no kuten, so nothing here declares what its work is \
                     aimed at — `yidam kuten adopt <name>` declares one, and holding none is a \
                     supported state"
                        .to_string(),
                ),
                ..Default::default()
            };
        };
        let profile = match crate::kuten::read_profile(root, &declaration.name) {
            Ok(p) => p,
            Err(e) => {
                return Self {
                    kuten: Some(declaration.name.clone()),
                    revision: Some(declaration.revision),
                    undeclared: Some(format!(
                        "the vendored `{}` profile is unreadable: {e:#}",
                        declaration.name
                    )),
                    ..Default::default()
                }
            }
        };
        let Some(profile) = profile else {
            return Self {
                kuten: Some(declaration.name.clone()),
                revision: Some(declaration.revision),
                undeclared: Some(format!(
                    "`{}` is declared and not vendored here — re-vendor the prelude, or record a \
                     superseding decision",
                    declaration.name
                )),
                ..Default::default()
            };
        };
        Self {
            kuten: Some(declaration.name),
            revision: Some(declaration.revision),
            phase_types: profile
                .phases
                .as_ref()
                .map(|p| p.types.clone())
                .unwrap_or_default(),
            question_pressure: profile
                .question_pressure
                .as_ref()
                .map(|q| q.kind.name().to_string()),
            undeclared: None,
        }
    }
}

/// Where this repository is in its loop.
#[derive(Debug, serde::Serialize)]
pub struct CycleReport {
    /// What is owed — `due`'s ten clocks, read through `due`'s own reader and unchanged.
    pub owed: Vec<Clock>,
    /// The manifest's steps whose committed receipt does not stand at the tip — owed as surely
    /// as a due clock, and the half `due` cannot report (#1440).
    ///
    /// **`stale_steps` and not `stale`**, for `blocking`'s reason below: the schema's flat
    /// namespace already gives `stale` to `regen --check`, as an array of REGEN blocks.
    pub stale_steps: Vec<StaleStep>,
    /// Why the step half could not be read, when it could not: the planner's own refusal,
    /// verbatim. `None` both when it was read and when there is no manifest to read — a corpus
    /// declaring no capabilities has asked for nothing, which is not a gap in this report.
    pub stale_steps_unread: Option<String>,
    /// What is in flight — the unsettled inquiry refs `phases` lists.
    pub in_flight: Vec<InFlight>,
    /// What is blocked — what `lint`'s ratchet and `graph-check` would fail on today.
    ///
    /// **`blocking` on the wire and not `blocked`**, and the rename is not cosmetic.
    /// `report.schema.json`'s property namespace is flat across every report, and `blocked`
    /// is already `rename`'s — an array of *strings* saying why a rename cannot proceed. One
    /// name cannot be an array of strings in one report and an array of findings in another;
    /// that is the defect the contract's own `rejected.code` set was repaired for, where
    /// three lint check ids had been borrowed into a vocabulary about rejected steps.
    /// Widening the schema would have kept the name and cost `rename` its type.
    ///
    /// The word survives where it belongs: the text report still heads this half *blocked*,
    /// because that is the question a reader asks. `blocking` is what the list holds — the
    /// findings doing it.
    #[serde(rename = "blocking")]
    pub blocked: Vec<Blocked>,
    /// What is next, in this command's ranking. See the module header: the ranking is an
    /// argument made here, not an order read off a kuten.
    pub next: Vec<Act>,
    pub practice: Practice,
    /// Clocks past their interval. `due`'s count, carried so a consumer need not re-derive it.
    pub due: usize,
    pub strict: bool,
    /// What moved since the last round recorded on this branch (#1443). **Absent unless asked
    /// for** with `--since-last`, and absent on the MCP tool, which takes no arguments: a field
    /// that is absent was not asked, where a null would have read as asked and empty.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since_last: Option<SinceLast>,
    /// Why there is no delta when one was asked for — no round recorded on this branch, or a
    /// record this binary cannot read. Exactly one of this and [`Self::since_last`] is present
    /// on a `--since-last` run, so a missing record is never reported as nothing having moved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since_last_unread: Option<String>,
    /// Every gating finding behind [`Self::blocked`], accepted ones included: what a round
    /// records, and not on the wire — the blocking half is what the report says about them.
    #[serde(skip)]
    pub findings: Vec<Finding>,
    /// The halves a hook ran out of time before reading (#2724), and the in-flight half where git
    /// could not list the branches (#3138). Not on the wire: `yidam cycle` waits for every half
    /// and says the second on stderr, and `owed`'s phases clock gives the reason.
    #[serde(skip)]
    pub unread: Vec<Unread>,
    /// Whether the run exits zero. True unless `--strict` and something is owed — a due clock or
    /// a stale step — or blocked.
    /// Being owed is not a defect, and this field exists so a consumer does not infer one.
    pub passed: bool,
}

impl CycleReport {
    /// Fill in the delta from `last`, the record as it loaded, or the reason there is none.
    pub(crate) fn compare(
        &mut self,
        last: std::result::Result<Option<Round>, String>,
        now: &Round,
    ) {
        let delta = match last {
            Ok(Some(last)) => SinceLast::of(&last, now),
            Ok(None) => Err(round::no_record(now.branch.as_deref())),
            Err(why) => Err(why),
        };
        match delta {
            Ok(delta) => self.since_last = Some(delta),
            Err(why) => self.since_last_unread = Some(why),
        }
    }

    fn is_unread(&self, half: Half) -> bool {
        self.unread.iter().any(|u| u.half == half)
    }
}

// ── the four halves ───────────────────────────────────────────────────────────

/// A manifest step that `yidam run` would invoke.
#[derive(Debug, serde::Serialize)]
pub struct StaleStep {
    pub step: String,
    /// `stale`, or `unknown` when a step earlier in the plan would write what this one reads.
    /// Both are owed: a run invokes the first and then decides the second.
    pub freshness: Freshness,
    /// The planner's reason, verbatim.
    pub because: String,
}

/// The manifest's half of what is owed, read the way `cluster admit` reads it.
///
/// `due` has no clock for this, because a stale step is stale rather than stale after N days,
/// and `due`'s table is a table of declared intervals — `admit`'s argument for asking it
/// beside `due` rather than inside it, and this command's for the same. Before #1440 `cycle`
/// did not ask it at all, so a corpus whose manifest was a commit behind reported nothing owed
/// and `next` said the loop was quiet while `cluster admit` admitted a run.
///
/// **Local refs only.** `admit` fetches `propose/*` first because it reads a single-branch
/// clone; this reads the checkout it stands in, so a proposed result is fresh here exactly
/// when `yidam run --dry-run` would say it is, and `cycle` stays offline.
///
/// **A refusal is reported, not raised.** The planner refuses a detached HEAD and a plan this
/// binary cannot invoke; either would otherwise turn a report about four halves into an
/// error about one, and the other three are still true.
fn stale_steps(root: &Path) -> (Vec<StaleStep>, Option<String>) {
    if !root.join(MANIFEST).exists() {
        return (Vec::new(), None);
    }
    match plan_and_write(root, None, true) {
        Ok(plan) => (
            plan.steps
                .into_iter()
                .filter(|s| s.freshness != Freshness::Fresh)
                .map(|s| StaleStep {
                    step: s.step,
                    freshness: s.freshness,
                    because: s.because,
                })
                .collect(),
            None,
        ),
        Err(e) => (Vec::new(), Some(format!("{e:#}"))),
    }
}

/// The unsettled inquiry refs.
///
/// `phases`' own rows, filtered on the state it publishes. Reading the refs directly would be
/// the third implementation of one predicate this repository has had to consolidate.
///
/// The rows are the ones `due`'s phases clock read, passed rather than read again (#2261).
fn in_flight(rows: &[crate::cmd::phases::PhaseRow]) -> Vec<InFlight> {
    rows.iter()
        .filter(|r| r.is_in_flight())
        .map(|r| InFlight {
            name: r.name.clone(),
            ref_name: r.ref_name.clone(),
            owner: r.owner.clone(),
            started: r.started.clone(),
            commits: r.commits,
        })
        .collect()
}

/// What would fail a gate today.
///
/// **`lint`'s findings are read through the baseline ratchet, not off the raw run**, and the
/// difference is the whole meaning of this half. A corpus carrying two hundred blessed
/// error-severity findings is not blocked by them: it agreed to them, `yidam lint` is green,
/// and listing them here would tell a reader that a repository doing exactly what it agreed
/// to has two hundred things to fix. What blocks is what `lint` itself gates on — a finding
/// introduced against the baseline, a baseline entry that has outlived its expiry, a stale
/// entry the run no longer reproduces, an `expire_after` no decision record argues, and a
/// baseline that does not parse.
///
/// `graph-check` has no ratchet and needs none: it gates on `passed`, and every issue it
/// lists is one.
fn blocked(
    root: &Path,
    history: &std::sync::Arc<crate::cmd::lint::ttl::History>,
) -> (Vec<Blocked>, Vec<Finding>) {
    let mut out = Vec::new();
    let mut findings = Vec::new();

    let opts = crate::cmd::lint::Options {
        history: history.clone(),
        ..Default::default()
    };
    let checks = crate::cmd::lint::run_checks(root, &opts);
    // `lint`'s own gate, so the two cannot disagree about one baseline (#1613). A baseline
    // that does not parse fails `yidam lint`, so it blocks here too. Reading it as an empty
    // baseline would report every finding it forgives as introduced.
    let baseline_file = crate::paths::slash(&crate::cmd::lint::baseline::path(Path::new("")));
    let diff = match crate::cmd::lint::baseline::gate(root, &checks) {
        Ok(g) => g.diff,
        Err(e) => {
            out.push(Blocked {
                gate: "lint",
                check: BASELINE.to_string(),
                node: Some(baseline_file.clone()),
                detail: format!(
                    "the baseline cannot be read — {}",
                    crate::cmd::lint::baseline::reason(&e)
                ),
                remedy: match e.is::<crate::record_format::Newer>() {
                    true => "yidam lint  (with the yidam that wrote the baseline)".to_string(),
                    false => "yidam lint  (fix the baseline so it parses)".to_string(),
                },
            });
            Default::default()
        }
    };
    if diff.argument.fails() {
        out.push(Blocked {
            gate: "lint",
            check: EXPIRE_RECORD.to_string(),
            node: Some(baseline_file.clone()),
            detail: diff
                .argument
                .line()
                .map(|l| l.trim_start_matches("lint: ").to_string())
                .unwrap_or_default(),
            remedy: match diff.argument {
                Argument::Unargued { .. } => {
                    "yidam lint  (write a decision record that states the baseline's \
                     expire_after, and name it in expire_record)"
                }
                _ => {
                    "yidam lint  (make expire_record name a decision record that states the \
                     baseline's expire_after)"
                }
            }
            .to_string(),
        });
    }

    // What a round records: every violation the gate would count, accepted or not, by the
    // baseline's own identity. Not only the blocking ones, because a round that fixes a finding
    // the baseline forgave has still fixed it — and the blocking half would report that fix as
    // a *new* blocker, "the baseline is stale".
    for check in &checks {
        for v in check.violations.iter().filter(|v| check.gates(v)) {
            findings.push(Finding {
                gate: "lint".to_string(),
                check: check.id.to_string(),
                node: v.node.clone(),
            });
        }
    }

    for i in &diff.introduced {
        out.push(Blocked {
            gate: "lint",
            check: i.check.clone(),
            node: Some(i.node.clone()),
            detail: "introduced against the baseline".to_string(),
            remedy: format!(
                "yidam lint --explain  (fix it, or `--bless` to accept it: {})",
                i.check
            ),
        });
    }
    for e in &diff.expired {
        out.push(Blocked {
            gate: "lint",
            check: e.check.clone(),
            node: Some(e.node.clone()),
            detail: format!(
                "baseline entry past its expiry, {} commit(s) old",
                e.commits
            ),
            remedy: "yidam lint  (the repository agreed to deal with this and has not)".to_string(),
        });
    }
    for (check, node) in &diff.resolved {
        out.push(Blocked {
            gate: "lint",
            check: check.clone(),
            node: Some(node.clone()),
            detail: "in the baseline and no longer found — the baseline is stale".to_string(),
            remedy: "yidam lint --bless  (record that it is fixed)".to_string(),
        });
    }

    let gc = crate::corpus::graph_check::graph_check_data(&crate::corpus::Corpus::open(root));
    if !gc.passed {
        for n in gc.classes_with_issues.iter().chain(&gc.nodes_with_issues) {
            out.push(Blocked {
                gate: "graph-check",
                check: GRAPH.to_string(),
                node: Some(n.node.clone()),
                detail: n
                    .issues
                    .iter()
                    .map(|i| i.text.as_str())
                    .collect::<Vec<_>>()
                    .join("; "),
                remedy: "yidam graph-check".to_string(),
            });
            findings.push(Finding {
                gate: "graph-check".to_string(),
                check: GRAPH.to_string(),
                node: n.node.clone(),
            });
        }
    }

    (out, findings)
}

/// The gates as [`blocked`] reads them, behind the refusals `lint` makes first: what an act is
/// settled against (#2421), without the clocks and the plan a full report also reads.
fn read_gates(root: &Path) -> Result<(Vec<Blocked>, Vec<Finding>)> {
    let config = crate::config::Config::at(root);
    config.strict()?;
    crate::cmd::lint::refuse_unloadable(root, &config)?;
    Ok(blocked(root, &Default::default()))
}

/// What to do next, in this command's ranking.
///
/// **Blocked, then owed, then in flight, then practice.** The argument is in the module
/// header, and the ranking is this command's rather than a kuten's, because no kuten declares
/// one. Each half contributes its own acts; a half that found nothing contributes none, and a
/// report that names no act at all says so rather than printing an empty heading.
///
/// An owed clock contributes the remedy `due` already computed for it — the ten remedies
/// that are not this command's to invent, and nine of the ten are a person's to do. A
/// clock in any other state contributes nothing here: an unset clock's remedy is to set it,
/// which is a thing to do about the configuration rather than about the corpus, and `due` is
/// where that is said.
fn next_acts(
    blocked: &[Blocked],
    owed: &[Clock],
    stale_steps: &[StaleStep],
    in_flight: &[InFlight],
    practice: &Practice,
) -> Vec<Act> {
    let mut out = Vec::new();

    // One act per gate, not one per finding. A reader with forty introduced findings has one
    // thing to do, and forty rows under "what is next" is the shape of list people skim.
    for gate in ["lint", "graph-check"] {
        let n = blocked.iter().filter(|b| b.gate == gate).count();
        if n == 0 {
            continue;
        }
        // Each node once, in the order the gate reported it.
        let mut targets: Vec<String> = Vec::new();
        for node in blocked
            .iter()
            .filter(|b| b.gate == gate)
            .filter_map(|b| b.node.clone())
        {
            if !targets.contains(&node) {
                targets.push(node);
            }
        }
        out.push(Act {
            source: Source::Blocked,
            act: format!("yidam {gate}"),
            why: format!("{n} finding(s) would fail this gate today"),
            // A person act, though the prose names a command: the command lists the findings
            // and fixing them is an edit. See [`Actor`].
            actor: Actor::Person,
            targets,
        });
    }

    for c in owed.iter().filter(|c| c.state == State::Due) {
        let Some(remedy) = &c.remedy else { continue };
        out.push(Act {
            source: Source::Owed,
            act: remedy.clone(),
            why: format!("the {} clock is due — {}", c.id, c.detail),
            // `due` sets the two together; a remedy without one is a builder that forgot, and
            // the safe reading of a missing kind is the one a consumer is told to use.
            actor: c.actor.clone().unwrap_or(Actor::Person),
            targets: c.targets(),
        });
    }

    // One act for the whole manifest, for the gates' reason above: `yidam run` invokes every
    // stale step in plan order, so a reader with three stale steps has one thing to do.
    if !stale_steps.is_empty() {
        let names: Vec<&str> = stale_steps.iter().map(|s| s.step.as_str()).collect();
        out.push(Act {
            source: Source::Owed,
            act: "yidam run".to_string(),
            why: format!(
                "{} step(s) have no receipt matching the tip — {}",
                names.len(),
                names.join(", ")
            ),
            actor: Actor::tool(acts::ToolAct::Run),
            targets: names.iter().map(|n| n.to_string()).collect(),
        });
    }

    // Not a remedy, because a phase in flight is not a thing owed: it is work already being
    // done, and the act is to finish it. `due`'s phases clock says when one has been in
    // flight too long, and that arrives through the owed half above rather than twice.
    for f in in_flight {
        out.push(Act {
            source: Source::InFlight,
            act: format!("settle or continue {}", f.ref_name),
            why: format!(
                "in flight since {}, {} commit(s) ahead of the baseline",
                f.started, f.commits
            ),
            actor: Actor::Person,
            targets: vec![f.ref_name.clone()],
        });
    }

    // RFC-0028 §5: the pressure slot creates pressure toward a kind of question; `cycle` may
    // name it as a next act, and nothing writes. What is named is the declaration, never a
    // measurement of how far this corpus is from it — that is `yidam kuten check`, and
    // computing it here would be this report's second implementation of a question it does
    // not own.
    if let Some(kind) = &practice.question_pressure {
        out.push(Act {
            source: Source::Practice,
            act: format!("open a {kind} question, or bound the next work into a phase"),
            why: match practice.phase_types.as_slice() {
                [] => format!(
                    "this corpus's practice presses toward {kind} questions — `yidam kuten \
                     check` reports where its history and its declaration disagree"
                ),
                types => format!(
                    "this corpus's practice presses toward {kind} questions, and names its phase \
                     types as {} — a set, in no declared order",
                    types.join(", ")
                ),
            },
            actor: Actor::Person,
            targets: Vec::new(),
        });
    }

    out
}

// ── assembly ──────────────────────────────────────────────────────────────────

/// Read every half against `root`.
///
/// `today` is passed rather than read, for `due`'s reason: five of the ten clocks count days,
/// and a report whose own tests depend on the day they run is the failure `lint::today_iso`
/// describes.
pub(crate) fn read_cycle(root: &Path, strict: bool, today: i64) -> Result<CycleReport> {
    read_cycle_with(root, strict, today, crate::cmd::due::TemplateRead::Live)
}

/// [`read_cycle`], with the template clock's read chosen: a hook reads the listing it kept
/// rather than asking the origin on every turn (#2257).
pub(crate) fn read_cycle_with(
    root: &Path,
    strict: bool,
    today: i64,
    origin: crate::cmd::due::TemplateRead,
) -> Result<CycleReport> {
    let mut halves = Halves::default();
    read_halves(root, today, origin, &mut |read| halves.take(read))?;
    Ok(halves.report(root, strict))
}

/// What [`read_halves`] says as it goes, in order.
pub(crate) enum Read {
    /// This half is about to be read.
    Began(Half),
    /// The rows, or why git could not list them.
    InFlight(std::result::Result<Vec<InFlight>, String>),
    Findings(Vec<Blocked>, Vec<Finding>),
    Due(Vec<Clock>),
    StaleSteps(Vec<StaleStep>, Option<String>),
}

/// The halves of a report that have been read so far. One still `None` was not read, which is
/// not the same as read and empty.
#[derive(Default)]
pub(crate) struct Halves {
    /// The half being read, or the last one that was.
    pub(crate) reading: Option<Half>,
    in_flight: Option<std::result::Result<Vec<InFlight>, String>>,
    findings: Option<(Vec<Blocked>, Vec<Finding>)>,
    due: Option<Vec<Clock>>,
    stale_steps: Option<(Vec<StaleStep>, Option<String>)>,
}

impl Halves {
    pub(crate) fn take(&mut self, read: Read) {
        match read {
            Read::Began(half) => self.reading = Some(half),
            Read::InFlight(rows) => self.in_flight = Some(rows),
            Read::Findings(blocked, findings) => self.findings = Some((blocked, findings)),
            Read::Due(clocks) => self.due = Some(clocks),
            Read::StaleSteps(steps, unread) => self.stale_steps = Some((steps, unread)),
        }
    }

    /// The halves nothing was read for, in the order they are read.
    pub(crate) fn unread(&self) -> Vec<Half> {
        Half::ALL
            .into_iter()
            .filter(|half| match half {
                Half::InFlight => self.in_flight.is_none(),
                Half::Findings => self.findings.is_none(),
                Half::Due => self.due.is_none(),
                Half::StaleSteps => self.stale_steps.is_none(),
            })
            .collect()
    }

    /// The report over what was read. A half that was not is empty here, and the caller that let
    /// one go unread names it in [`CycleReport::unread`].
    pub(crate) fn report(self, root: &Path, strict: bool) -> CycleReport {
        let (in_flight, unread) = match self.in_flight {
            Some(Err(why)) => {
                let unread = Unread {
                    half: Half::InFlight,
                    why: format!("git could not be asked: {why}"),
                    last_read: None,
                };
                (Vec::new(), vec![unread])
            }
            read => (read.and_then(|r| r.ok()).unwrap_or_default(), Vec::new()),
        };
        let (blocked, findings) = self.findings.unwrap_or_default();
        let owed = self.due.unwrap_or_default();
        let (stale_steps, stale_steps_unread) = self.stale_steps.unwrap_or_default();
        let due = owed.iter().filter(|c| c.state == State::Due).count();
        let practice = Practice::read(root);
        let next = next_acts(&blocked, &owed, &stale_steps, &in_flight, &practice);
        CycleReport {
            passed: !strict || (due == 0 && stale_steps.is_empty() && blocked.is_empty()),
            owed,
            stale_steps,
            stale_steps_unread,
            in_flight,
            blocked,
            next,
            practice,
            due,
            strict,
            since_last: None,
            since_last_unread: None,
            findings,
            unread,
        }
    }
}

/// Read every half a round records, and say each as it is read.
///
/// Said and not returned, so a caller with a [limit](limit::Limit) keeps the halves it got
/// when it stops waiting for the rest (#2724). In [`Half::ALL`]'s order.
pub(crate) fn read_halves(
    root: &Path,
    today: i64,
    origin: crate::cmd::due::TemplateRead,
    say: &mut dyn FnMut(Read),
) -> Result<()> {
    let config = crate::config::Config::at(root);
    let cfg = config.strict()?;
    // `lint`'s own refusal, before the blocked half runs its checks (#2007). Beside a
    // `tonpa.toml` or `tonpa.lock` that does not load they report every citation into a
    // dependency as introduced, and a round would record findings the corpus does not have.
    crate::cmd::lint::refuse_unloadable(root, &config)?;
    // One `git log` over the catalog for the `due` half and the lint half both (#2256).
    let history = std::sync::Arc::<crate::cmd::lint::ttl::History>::default();

    say(Read::Began(Half::InFlight));
    let phases = crate::cmd::phases::collect_phases(root).map_err(|why| why.to_string());
    let phases = phases.as_deref().map_err(String::as_str);
    say(Read::InFlight(
        phases.map(in_flight).map_err(str::to_string),
    ));

    say(Read::Began(Half::Findings));
    let (blocked, findings) = blocked(root, &history);
    say(Read::Findings(blocked, findings));

    say(Read::Began(Half::Due));
    let owed = crate::cmd::due::read_clocks_with_phases(
        &crate::corpus::Corpus::open(root),
        cfg,
        today,
        &crate::env::Env::process(),
        phases,
        origin,
        &history,
    )?;
    say(Read::Due(owed));

    say(Read::Began(Half::StaleSteps));
    let (steps, unread) = stale_steps(root);
    say(Read::StaleSteps(steps, unread));
    Ok(())
}

/// What a round asks of `cycle` beyond the report.
#[derive(Debug, Clone, Copy, Default)]
pub struct RoundOpts {
    /// Compare against the last round recorded on this branch.
    pub since_last: bool,
    /// Record this round, after any comparison.
    pub record: bool,
    /// Render the token-budgeted brief instead of the full text report, with this budget.
    pub brief: Option<usize>,
}

/// The default `--budget` for `--brief`, in `pack`'s tokens (one per four bytes).
///
/// Sized to open a session without crowding it: about two thousand bytes, which holds a
/// header, five acts, and a few lines of each half.
pub const BRIEF_BUDGET: usize = 500;

/// Compare and record, in that order, and return the round this run saw.
///
/// **Compare first.** `--since-last --record` is the loop's step — what did the last round
/// leave, then remember this one — and recording first would compare a round with itself.
pub(crate) fn with_round(root: &Path, report: &mut CycleReport, opts: RoundOpts) -> Result<Round> {
    let mut now = Round::of(root, report);
    let last = round::load(root, now.branch.as_deref());
    // As a hook's round does, so the next one is compared with something that was read.
    now.carry(last.as_ref().ok().and_then(Option::as_ref));
    if opts.since_last || opts.brief.is_some() {
        report.compare(last, &now);
    }
    if opts.record {
        round::store(root, &now)?;
    }
    Ok(now)
}

/// `yidam cycle`. Read-only, offline, and exits zero however much is owed unless `--strict`.
pub fn cycle(
    root: Option<&std::path::Path>,
    strict: bool,
    rounds: RoundOpts,
    format: crate::report::Format,
) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    require_yidam_repo(&root)?;
    if rounds.brief.is_some() && format.is_json() {
        anyhow::bail!(
            "`--brief` is a text rendering, cut to a budget — `--format json` already carries every \
             field it summarizes, uncut. Pass one or the other."
        );
    }
    let mut report = read_cycle(&root, strict, crate::dates::today_days())?;
    let now = with_round(&root, &mut report, rounds)?;
    let passed = report.passed;
    // The text says it under the half it is about.
    for u in report.unread.iter().filter(|_| format.is_json()) {
        crate::stderr::log_line!("warning: `{}` was not read: {}", u.half.name(), u.why);
    }
    // A recorded round is counted against the session's budget (#2406). Told in text only:
    // the JSON report is the report, and the session is this checkout's, not the corpus's.
    let secs = session::now_secs();
    let session = if rounds.record {
        Some(session::count_round(
            &root,
            &crate::env::Env::process(),
            secs,
        )?)
    } else {
        session::load(&root)
    };

    crate::report::gate(&root, format, report, passed, |r| match rounds.brief {
        Some(budget) => {
            let lines = session
                .as_ref()
                .map(|s| s.brief_lines(secs))
                .unwrap_or_default();
            println!("{}", render_brief(r, &now, budget, &lines));
        }
        None => {
            println!("{}", render(r, &root));
            if let Some(s) = session.as_ref().filter(|_| rounds.record) {
                println!("\n{}", s.round_line(secs));
            }
        }
    })
}

/// The text report.
///
/// Four headed halves in the order the question is asked — where am I, and what is next —
/// and a closing sentence carrying `due`'s argument, because this report composes `due` and
/// inherits the reading it has to prevent: a reader shown four lists with counts on them
/// will reach for the reading they already have, that a report with numbers in it is a list
/// of problems.
pub(crate) fn render(report: &CycleReport, root: &Path) -> String {
    let mut out = format!("yidam cycle — {}\n\n", root.display());

    let _ = writeln!(out, "owed");
    if report.owed.iter().all(|c| c.state != State::Due) && report.stale_steps.is_empty() {
        let _ = writeln!(out, "  nothing is due");
    }
    for c in report.owed.iter().filter(|c| c.state == State::Due) {
        let _ = writeln!(out, "  {:<10} {}", c.id, c.detail);
    }
    for s in &report.stale_steps {
        let _ = writeln!(out, "  {:<10} step {} — {}", "run", s.step, s.because);
    }
    if let Some(why) = &report.stale_steps_unread {
        let _ = writeln!(
            out,
            "  (the manifest's steps could not be planned, so whether one is owed is unread: {why})"
        );
    }
    let unset = report
        .owed
        .iter()
        .filter(|c| c.state == State::Undeclared)
        .count();
    if unset > 0 {
        let _ = writeln!(
            out,
            "  ({unset} clock(s) have no interval declared and can never come due — `yidam due`)"
        );
    }

    let _ = writeln!(out, "\nin flight");
    let unread = report.unread.iter().find(|u| u.half == Half::InFlight);
    if let Some(u) = unread {
        let _ = writeln!(out, "  not read — {}", u.why);
    } else if report.in_flight.is_empty() {
        let _ = writeln!(out, "  nothing in flight");
    }
    for f in &report.in_flight {
        let _ = writeln!(
            out,
            "  {:<10} {} — {} commit(s) since {}",
            f.ref_name, f.name, f.commits, f.started
        );
    }

    let _ = writeln!(out, "\nblocked");
    if report.blocked.is_empty() {
        let _ = writeln!(out, "  nothing is blocked");
    }
    for b in &report.blocked {
        let _ = writeln!(
            out,
            "  {:<10} {} {}",
            b.gate,
            b.node.as_deref().unwrap_or(""),
            b.detail
        );
    }

    if report.since_last.is_some() || report.since_last_unread.is_some() {
        let _ = writeln!(out, "\nsince the last round");
    }
    if let Some(why) = &report.since_last_unread {
        let _ = writeln!(out, "  {why}");
    }
    if let Some(d) = &report.since_last {
        let _ = writeln!(out, "  (recorded at {}; + arrived, - left)", d.since());
        let lines = d.lines();
        if lines.is_empty() {
            let _ = writeln!(out, "  nothing moved");
        }
        for l in lines {
            let _ = writeln!(out, "  {l}");
        }
    }

    let _ = writeln!(out, "\nnext");
    for a in &report.next {
        let _ = writeln!(out, "  {:<10} {}", a.source.heading(), a.act);
        let _ = writeln!(out, "  {:<10} → {}", "", a.why);
    }
    // The declaration half, said where a reader will look for it and said as what it is. A
    // repository holding no kuten is told this half needs one; it is not told that it is
    // broken, and it still got the three halves above.
    //
    // **Before the quiet line and not after**, which is where it was: a report that says
    // "nothing to do" and then prints a line about the practice is telling a reader two
    // things in the wrong order, and the one that reads as the conclusion is the one that
    // is not.
    if let Some(why) = &report.practice.undeclared {
        let _ = writeln!(out, "  {:<10} {why}", "practice");
    }
    if report.next.is_empty() {
        let _ = writeln!(out, "  {}", quiet(report));
    }

    let owed = match (report.due, report.stale_steps.len()) {
        (0, 0) => None,
        (d, 0) => Some(format!("{d} clock(s) due")),
        (0, s) => Some(format!("{s} step(s) stale")),
        (d, s) => Some(format!("{d} clock(s) due and {s} step(s) stale")),
    };
    let head = match (owed, report.blocked.len()) {
        (None, 0) => "Nothing is due and nothing is blocked.".to_string(),
        (None, b) => format!("Nothing is due; {b} finding(s) would fail a gate."),
        (Some(o), 0) => format!("{o}, nothing blocked."),
        (Some(o), b) => format!("{o}, and {b} finding(s) would fail a gate."),
    };
    // Stated on every run, including the quiet one, for `due`'s reason: it is the sentence
    // that keeps the report from being read as a gate, and the reader who only ever sees the
    // clean run is exactly the reader who needs to be told what the clean run means.
    let line = if report.strict && !report.passed {
        "Being owed is not being broken — `--strict` is exiting nonzero on what is owed or \
         blocked, because you asked it to."
    } else {
        "Being owed is not being broken. `yidam doctor` answers what is wrong, and `yidam \
         lint` is the gate."
    };
    // The ranking is an argument, and a reader who is about to act on it is owed the fact
    // that no profile declared it. Said once, at the bottom, rather than beside every act.
    let ranking = "The order under `next` is this command's — blocked, owed, in flight, \
                   practice — and not a kuten's: no profile declares a phase order.";
    let _ = write!(out, "\n{head}\n{line}\n{ranking}");
    out
}

/// What `next` says when it names nothing.
///
/// Not *quiet* where the manifest's steps could not be planned, on a detached HEAD for one: a
/// step may be owed, and the reader who stops at this line would never learn it (#2563).
fn quiet(report: &CycleReport) -> &'static str {
    if !report.unread.is_empty() {
        return "nothing known to do — part of this round was not read";
    }
    match report.stale_steps_unread {
        None => "nothing to do — the loop is quiet",
        Some(_) => {
            "nothing known to do — whether a manifest step is owed is unread, as `owed` says"
        }
    }
}

/// `--brief`: the report cut to `budget` tokens, to open a session with (#1443).
///
/// Written to be pasted or injected as a session's first context — after a compaction most of
/// all: the 2026-11-04 scan found agents resuming mid-task, and in 1,681 calls after a
/// compaction not one asked where the loop stood. So the acts come first, then the delta, then the halves: a reader cut
/// short should lose the detail and keep what to do.
///
/// **The budget is `pack`'s arithmetic**, a token per four bytes, and it is a ceiling. A brief
/// that fits is printed whole. Otherwise lines are added in that order while they fit, and the
/// brief says how many it left out and where they are ([`fit`]).
///
/// Four lines are kept whatever the budget. The header and the closing line are, because a brief
/// that does not say what it is will be read as the whole report. The `blocking` and `in flight`
/// lines are, because they come last and every cut took them first (#3258): a session then
/// opened without knowing whether a gate would fail.
pub(crate) fn render_brief(
    report: &CycleReport,
    now: &Round,
    budget: usize,
    session: &[String],
) -> String {
    /// Items shown per half before the rest is counted, so one long half cannot spend the
    /// whole budget.
    const PER_HALF: usize = 5;

    // What the run may spend rides in the header, so no cut can drop it (#2406).
    let mut header = format!(
        "yidam cycle --brief — {} at {}",
        now.branch
            .as_deref()
            .map_or_else(|| "detached HEAD".to_string(), |b| format!("branch {b}")),
        now.short_head()
    );
    for line in session {
        header.push('\n');
        header.push_str(line);
    }
    let footer = "Being owed is not being broken. `yidam cycle` is the full report.";

    let mut body: Vec<String> = Vec::new();
    // First, because every line under it is read differently for it.
    if !report.unread.is_empty() {
        body.push(round::not_read(&report.unread));
    }
    let capped = |items: Vec<String>, body: &mut Vec<String>| {
        let n = items.len();
        body.extend(items.into_iter().take(PER_HALF));
        if n > PER_HALF {
            body.push(format!("  …and {} more", n - PER_HALF));
        }
    };

    if report.next.is_empty() {
        body.push(format!("next: {}", quiet(report)));
    } else {
        body.push("next:".to_string());
        capped(
            report
                .next
                .iter()
                .enumerate()
                .map(|(i, a)| {
                    format!(
                        "  {}. [{}] {} — {}",
                        i + 1,
                        a.actor.kind().name(),
                        a.act,
                        a.why
                    )
                })
                .collect(),
            &mut body,
        );
    }

    match (&report.since_last, &report.since_last_unread) {
        (Some(d), _) => {
            let lines = d.lines();
            if lines.is_empty() {
                body.push(format!("since the round at {}: nothing moved", d.since()));
            } else {
                body.push(format!(
                    "since the round at {} (+ arrived, - left):",
                    d.since()
                ));
                capped(
                    lines.into_iter().map(|l| format!("  {l}")).collect(),
                    &mut body,
                );
            }
        }
        (None, Some(why)) => body.push(format!("since the last round: {why}")),
        (None, None) => {}
    }

    let mut owed: Vec<String> = report
        .owed
        .iter()
        .filter(|c| c.state == State::Due)
        .map(|c| format!("  {} — {}", c.id, c.detail))
        .collect();
    owed.extend(
        report
            .stale_steps
            .iter()
            .map(|s| format!("  run step {} — {}", s.step, s.because)),
    );
    let owed_unread = report.is_unread(Half::Due) || report.is_unread(Half::StaleSteps);
    if owed.is_empty() && owed_unread {
        body.push("owed: not read in full".to_string());
    } else if owed.is_empty() {
        body.push("owed: nothing is due".to_string());
    } else {
        // Counted, so that a cut right under this line does not read as nothing owed.
        body.push(format!("owed: {}", owed.len()));
        capped(owed, &mut body);
    }
    // The planner's refusal can run to a paragraph, and end with the command to run. It is given
    // whole where the brief has room, and by its first line where it would cost other lines.
    let mut shorter = None;
    if let Some(why) = &report.stale_steps_unread {
        if let Some((first, _)) = why.split_once('\n') {
            shorter = Some((body.len(), format!("  (steps unread: {first} …)")));
        }
        body.push(format!("  (steps unread: {why})"));
    }

    let blocking = body.len();
    if report.is_unread(Half::Findings) {
        body.push("blocking: not read".to_string());
    } else if report.blocked.is_empty() {
        body.push("blocking: nothing".to_string());
    } else {
        body.push(format!("blocking: {}", report.blocked.len()));
        capped(
            report
                .blocked
                .iter()
                .map(|b| {
                    format!(
                        "  {} {} {}",
                        b.gate,
                        b.check,
                        b.node.as_deref().unwrap_or("")
                    )
                })
                .collect(),
            &mut body,
        );
    }

    let in_flight = body.len();
    if report.is_unread(Half::InFlight) {
        body.push("in flight: not read".to_string());
    } else if report.in_flight.is_empty() {
        body.push("in flight: nothing".to_string());
    } else {
        body.push(format!("in flight: {}", report.in_flight.len()));
        capped(
            report
                .in_flight
                .iter()
                .map(|f| format!("  {} — {} commit(s)", f.ref_name, f.commits))
                .collect(),
            &mut body,
        );
    }

    let pinned = [blocking, in_flight];
    fit(&header, body, shorter, &pinned, footer, budget)
}

/// `header`, `body` and `footer`, one to a line, cut to `budget` tokens.
///
/// Whole where it fits, and whole with the entry `shorter` names replaced where that is enough.
/// Otherwise the lines of `body` are added in order until one does not fit, those at `pinned` are
/// kept wherever they fall, and a note counts the rest. The note's length is reserved only here:
/// reserved for a brief that fits, it cut lines to make room for itself (#3258).
fn fit(
    header: &str,
    mut body: Vec<String>,
    shorter: Option<(usize, String)>,
    pinned: &[usize],
    footer: &str,
    budget: usize,
) -> String {
    let ceiling = budget.saturating_mul(4);
    let whole = |body: &[String]| {
        let text = format!("{header}\n{}\n{footer}", body.join("\n"));
        (text.len() <= ceiling).then_some(text)
    };
    if let Some(text) = whole(&body) {
        return text;
    }
    if let Some((at, line)) = shorter {
        body[at] = line;
        if let Some(text) = whole(&body) {
            return text;
        }
    }

    let note = |left: usize| {
        format!("({left} more line(s) past the {budget}-token budget — `yidam cycle`)")
    };
    // At the longest the note can be, so adding it cannot push the brief over the budget.
    let mut used = header.len() + 1 + note(body.len()).len() + 1 + footer.len();
    used += pinned.iter().map(|&i| body[i].len() + 1).sum::<usize>();

    let mut out = format!("{header}\n");
    let mut left = 0;
    for (i, line) in body.iter().enumerate() {
        if !pinned.contains(&i) {
            if left > 0 || used + line.len() + 1 > ceiling {
                left += 1;
                continue;
            }
            used += line.len() + 1;
        }
        out.push_str(line);
        out.push('\n');
    }
    if left > 0 {
        out.push_str(&note(left));
        out.push('\n');
    }
    out.push_str(footer);
    out
}

/// The two halves of the ledger of acts (#2421).
#[derive(clap::Subcommand, Debug)]
pub enum CycleCommand {
    /// Record what became of one act, on the ledger branch `yidam/acts`
    ///
    /// Run it when the act is settled. For an act you are about to undo, run it first: the gates
    /// are read now, and compared with the last round `cycle --record` kept on this branch.
    ///
    /// The working tree, the index, HEAD and the current branch are left alone. Nothing is
    /// pushed: the command prints the push that shares the entry.
    ///
    /// The argv is stored only when it is one `yidam cycle` hands out. Any other may hold a
    /// secret or somebody's words, so none of it is kept. The reason is stored as written.
    Settle {
        #[command(flatten)]
        root: crate::cmd::RootArg,
        /// What became of the act
        #[arg(value_enum)]
        outcome: acts::Outcome,
        /// Why, in one line of your own words. Required unless the act was kept. It is published
        /// with the branch, so quote no output, argument or person
        #[arg(long, value_name = "TEXT")]
        reason: Option<String>,
        /// The act, as `next` gave it
        #[arg(last = true, required = true, value_name = "ARGV")]
        argv: Vec<String>,
    },
    /// Show the acts rounds have tried, newest first, and which failed the last time
    ///
    /// Reads the local `yidam/acts` branch and the remote-tracking one together, so a fresh clone
    /// sees what was pushed. Reads only.
    Acts {
        #[command(flatten)]
        root: crate::cmd::RootArg,
        #[command(flatten)]
        format: crate::cmd::FormatArg,
    },
}

/// `yidam cycle`'s arguments (#1629).
///
/// What a round asks for beyond the report, `--budget`'s default with it, was assembled in the
/// binary. It is `CycleArgs::rounds` now, so a unit test can hold it.
//
// The subcommand is an `Option` because `yidam cycle` alone is the report.
#[derive(clap::Args, Debug)]
#[command(args_conflicts_with_subcommands = true)]
pub struct CycleArgs {
    #[command(subcommand)]
    sub: Option<CycleCommand>,
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Exit nonzero when anything is owed or blocked. For a cron or CI job that wants a
    /// signal off the whole loop rather than off one of its halves.
    #[arg(long)]
    strict: bool,
    /// Record this round under `.yidam/loop/<branch>.json`, after any comparison. Local
    /// state, never committed: the directory ignores itself.
    #[arg(long)]
    record: bool,
    /// Report what arrived and what left since the round last recorded on this branch.
    /// With no record, says so — that is not the same as nothing having moved.
    #[arg(long)]
    since_last: bool,
    /// A short text rendering cut to `--budget` tokens, to open a session with. Includes
    /// the delta whenever a round is recorded.
    #[arg(long)]
    brief: bool,
    /// The brief's ceiling, in `pack`'s tokens (one per four bytes).
    #[arg(long, requires = "brief", value_name = "TOKENS")]
    budget: Option<usize>,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl CycleArgs {
    /// What this round asks of `cycle` beyond the report. Reads no corpus.
    ///
    /// `--budget` is only a brief's ceiling, and clap refuses it without `--brief`; it is
    /// ignored without one all the same, so that is this function's rule and not the parser's.
    pub(crate) fn rounds(&self) -> RoundOpts {
        RoundOpts {
            since_last: self.since_last,
            record: self.record,
            brief: self.brief.then(|| self.budget.unwrap_or(BRIEF_BUDGET)),
        }
    }

    /// Run `yidam cycle` as these arguments ask.
    pub fn run(self) -> Result<()> {
        let rounds = self.rounds();
        match self.sub {
            None => {}
            Some(CycleCommand::Settle {
                root,
                outcome,
                reason,
                argv,
            }) => {
                let root = crate::paths::resolve_root(root.as_deref())?;
                require_yidam_repo(&root)?;
                let ask = acts::Settle {
                    outcome,
                    reason,
                    argv,
                };
                let settled = acts::settle(&root, &ask, session::now_secs())?;
                println!("{}", acts::render_settled(&settled));
                return Ok(());
            }
            Some(CycleCommand::Acts { root, format }) => {
                let root = crate::paths::resolve_root(root.as_deref())?;
                require_yidam_repo(&root)?;
                let report = acts::report(&root)?;
                return crate::report::finish(&root, format.value, report, |r| {
                    println!("{}", acts::render(r));
                });
            }
        }
        cycle(self.root.as_deref(), self.strict, rounds, self.format.value)
    }
}

#[cfg(test)]
mod args_tests {
    use super::{CycleArgs, BRIEF_BUDGET};
    use clap::Parser;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: CycleArgs,
    }

    fn parse(argv: &[&str]) -> CycleArgs {
        Harness::try_parse_from(std::iter::once("cycle").chain(argv.iter().copied()))
            .unwrap()
            .args
    }

    #[test]
    fn no_flag_asks_for_no_round() {
        let r = parse(&[]).rounds();
        assert!(!r.since_last && !r.record, "{r:?}");
        assert_eq!(r.brief, None);
    }

    #[test]
    fn each_round_flag_sets_its_own_field() {
        let r = parse(&["--since-last"]).rounds();
        assert!(r.since_last && !r.record, "{r:?}");
        let r = parse(&["--record"]).rounds();
        assert!(r.record && !r.since_last, "{r:?}");
    }

    #[test]
    fn a_brief_takes_the_default_budget_unless_one_is_given() {
        assert_eq!(parse(&["--brief"]).rounds().brief, Some(BRIEF_BUDGET));
        assert_eq!(
            parse(&["--brief", "--budget", "120"]).rounds().brief,
            Some(120)
        );
    }

    #[test]
    fn a_budget_without_a_brief_asks_for_no_brief() {
        // A combination clap refuses, set directly: the rule is the decision's, not clap's.
        let mut args = parse(&[]);
        args.budget = Some(120);
        assert_eq!(args.rounds().brief, None);
    }

    #[test]
    fn clap_refuses_a_budget_without_a_brief() {
        let err = Harness::try_parse_from(["cycle", "--budget", "120"])
            .err()
            .unwrap_or_else(|| panic!("`--budget` without `--brief` must be refused"));
        assert_eq!(err.kind(), clap::error::ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn strict_is_read_off_its_own_flag() {
        assert!(parse(&["--strict"]).strict);
        assert!(!parse(&["--record", "--since-last"]).strict);
    }
}

#[cfg(test)]
mod tests;
