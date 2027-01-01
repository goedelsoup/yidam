//! `yidam due` — the ten clocks, read together, on a schedule.
//!
//! Four clocks existed in a derived repository and nothing read them as a set: index
//! staleness, a catalog entry's TTL, how long a question has gone unanswered, and how long a
//! phase has been in flight. Each had a home — `doctor`, `lint`, `status`, `phases` — and
//! each answered when somebody already suspected something.
//!
//! The fifth had no home at all (#1200): how long a node has gone on citing a source from
//! before its latest version. The catalog clock measures a source's age, and a source
//! re-fetched yesterday with different bytes is young.
//!
//! The sixth is the far side's (#1467): a question this repository put to a corpus it depends
//! on, asked at a pin that corpus has since moved past. Nothing on this side noticed when the
//! far side answered, because nothing here recorded what was asked or at which commit.
//!
//! The seventh measures no age (#1491): whether every member of a universe the corpus
//! declared — the bills of a session, a body's meetings — has an instance. A derived corpus
//! held 28 bills of 1,555 listed and missed one that passed both chambers. Every other clock
//! asked whether what the corpus *holds* is fresh, and none could see what it lacked.
//!
//! The eighth is the template's (#1511): how many releases its origin has cut past this
//! repository's pin, since a date cannot tell a quiet upstream from a stale pin. It is the one
//! clock that reads the network, once; a hook reads a listing it kept a day instead (#2257).
//!
//! The ninth reads a date a node carries (RFC-0090, #2297): a renewal, a filing, a review. The
//! other eight measure ages the repository keeps about itself, and a date about the world was
//! a property nothing compared with today. `query` takes a literal date and has no clock.
//!
//! The tenth is the ontology's (RFC-0094, #2132): how many corpus commits have landed since
//! anyone recorded reading it. A class nobody has opened since genesis breaks nothing, so no
//! check could say so.
//!
//! A practice is not performed because you suspect something. It is performed because it is
//! time, and nothing here said it was time.
//!
//! # Why this is not `doctor`, and must not become it
//!
//! `doctor` answers *is this setup sound now*. It writes nothing, does no network, and exits
//! nonzero on what is wrong — three properties worth keeping, and the wrong three for a
//! practice. A diagnostic is read under suspicion; a schedule is read on a cadence.
//!
//! The distinction that matters most is in the verdicts. **What is due and what is wrong are
//! different reports.** A corpus with three expired sources is not unhealthy — nothing about
//! it is broken, no traversal will lie, and the gate is green. It is *owed*. Folding that
//! into `doctor`'s `warn` would tell a reader that a repository doing exactly what it is
//! meant to do has a problem, and the reader would learn to ignore the line.
//!
//! So [`State`] is its own enum rather than a reuse of `doctor`'s `Verdict`, and this command
//! exits zero however much is due unless `--strict` asks otherwise.
//!
//! # Intervals are declared, and seven of the eight that count were not
//!
//! A clock is an age and an interval, and the interval is never compiled in — the argument is
//! [`crate::config::LintConfig::escalate_after`]'s and applies unchanged: a number in the
//! binary is one corpus's judgement arriving in another that never agreed to it.
//!
//! One of the eight already had its interval declared in the right place: a source's TTL, per
//! entry or as `[catalog] ttl_days`. This command reads it there rather than restating it.
//! The other seven are `[due]` keys, absent by default, and a clock with no interval reports
//! what it measured and calls nothing due. The coverage clock's declaration is not an interval but a
//! universe — `[[due.coverage]]` — and with none declared it is unset in the same way. The
//! dates clock's is a window, `[[due.dates]]`, and it is unset the same way again.
//!
//! # What discharges a clock, checked rather than assumed
//!
//! #289 asks for a pass that reports what is due "and, under E4 (#269), proposes the commits
//! that would discharge them." Reading the clocks against what `propose` actually
//! drafts corrects that for all but one of them:
//!
//! | Clock | What discharges it |
//! |---|---|
//! | index | `yidam index build`. Not a commit `propose` can draft — it is a build. |
//! | catalog | `yidam propose`, which already drafts an `open:` per expired source. |
//! | questions | A person. Deciding a question is answered is the resolution event Article V confines to a sangha, and `propose` says so. |
//! | phases | A person. Merging a phase, or abandoning it, is not a mechanical consequence of a finding. |
//! | superseded | A person re-reading the source, and committing to the node under a verb that is not operational, or `extract:`; then the same for each node resting on it, where `rests_on` names how. Whether a claim survives a new edition is a judgement. |
//! | asks | A person reading the far side at its new pin, then marking the ask `answered` or moving its `pin:`. Whether a corpus answered a question is a reading of its text. |
//! | coverage | A person adding an instance per missing member, or narrowing the universe. Whether a listed bill belongs in this corpus is scope, which is a judgement. |
//! | template | A person re-vendoring with `mise run yidam-vendor-update`. A release can change the commit vocabulary or a check's severity, and whether to take it now is a judgement. |
//! | dates | A person doing what the date names, then committing the date it moves to. A drafted bump would discharge the clock with no renewal made. |
//! | ontology | A person reading the classes, then committing a decision record marked `reviews: ontology`. An edit to a class does not: a typo fix is not a review. |
//!
//! One of ten. That is the honest surface, and the remedy column says so per clock rather
//! than this command growing a `--propose` that would shell into a command a reader can run.

use crate::cmd::cycle::acts::ToolAct;
use crate::corpus::Corpus;
use crate::paths::require_yidam_repo;
use anyhow::Result;
use std::fmt::Write as _;
use std::path::Path;

/// Whether an act is a command to run or a judgement to make — the one distinction an
/// unattended loop must get right (#1442).
///
/// A remedy was prose, and the prose mixed the two: `yidam propose  (drafts an \`open:\` …)` is
/// a command with advice beside it, and `yidam phases  (settle it, or say why it stands)` names
/// a command that *lists* the act rather than performing it. An agent reading either had to
/// parse English to learn whether running the command was the act. This table says it once,
/// beside this module's own table of what discharges each clock.
///
/// **A tool act is one whose `argv` is the act**, run with the report's `root` as the working
/// directory — the envelope carries `root`, so the command does not repeat it. Running a
/// command that only lists what to do is not a tool act: that is a person act whose prose names
/// where to look, which is why `yidam lint` under `blocked` is `person`. An agent may draft
/// what a person act asks for; it lands only by a person, under the commit invariant.
///
/// The prose stays beside it, because it is the argument; this is what a loop switches on.
/// Serialized by hand into `kind` and, on a tool act only, `argv`, so a person act carrying a
/// command cannot be constructed, let alone emitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Actor {
    /// Running this, from the report's `root`, is the act.
    Tool(Vec<String>),
    /// A judgement: what to do is named in the prose and the `targets`, and no command does it.
    Person,
}

impl Actor {
    /// A tool act, from the roster the ledger of acts stores an argv by (#2421).
    pub(crate) fn tool(act: ToolAct) -> Self {
        Self::Tool(act.argv().iter().map(|a| a.to_string()).collect())
    }

    pub const fn kind(&self) -> ActKind {
        match self {
            Self::Tool(_) => ActKind::Tool,
            Self::Person => ActKind::Person,
        }
    }
}

impl serde::Serialize for Actor {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeMap as _;
        let mut m = s.serialize_map(None)?;
        m.serialize_entry("kind", self.kind().name())?;
        if let Self::Tool(argv) = self {
            m.serialize_entry("argv", argv)?;
        }
        m.end()
    }
}

/// The `kind` an act carries. Fieldless so that [`ACT_KINDS`] can walk it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActKind {
    Tool,
    Person,
}

impl ActKind {
    /// The value a report carries — by hand, not by a serde rename rule, for `cycle::Source`'s
    /// reason (#1439).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Tool => "tool",
            Self::Person => "person",
        }
    }
}

/// Every `kind` an act can carry: the roster `$defs/act_kind` is compared against, built by a
/// successor `match` with no wildcard arm, as `COMMIT_KINDS` is.
pub const ACT_KINDS: [&str; 2] = {
    let mut out = [""; 2];
    let mut cur = Some(ActKind::Tool);
    let mut i = 0;
    while let Some(k) = cur {
        out[i] = k.name();
        cur = match k {
            ActKind::Tool => Some(ActKind::Person),
            ActKind::Person => None,
        };
        i += 1;
    }
    out
};

/// What one clock concluded.
///
/// Serialized lowercase, so a consumer switching on `"due"` need not know Rust's
/// capitalization habits.
///
/// Deliberately **not** `doctor`'s `Verdict`. The two enums would have the same shape and
/// mean different things: `Warn` says *this is probably wrong*, and `Due` says *this is
/// exactly right and it is time*. Sharing the type is how the two reports come to be read as
/// one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum State {
    /// The interval is declared and something is past it.
    Due,
    /// The interval is declared and nothing is past it.
    Ok,
    /// No interval is declared, so nothing here can be due. What was measured is still
    /// reported: a clock nobody has set is not a clock that reads zero.
    Undeclared,
    /// This corpus wrote down that it does not want what this clock measures, and named the
    /// record that argues it.
    ///
    /// **Not a quieter [`Undeclared`](Self::Undeclared).** The two look identical in a report
    /// and are opposite facts: one is a corpus that has not decided, and the other is a
    /// corpus that decided. Before this state existed the second could only present as the
    /// first, and the only remedy on offer was to declare an interval for an act nobody
    /// intends — a clock permanently due, which is the shape of row a reader learns to skip,
    /// and the cost is the three clocks beside it.
    Declined,
    /// The interval is declared and there is nothing to measure against — no history, no
    /// date, no index metadata — or the environment could not supply it: the template clock's
    /// origin, unreachable from here. The detail says which.
    Unmeasurable,
    /// This binary cannot perform the act that would discharge the clock, so the clock has no
    /// subject in this build whatever the corpus declared.
    ///
    /// **The only state that is a fact about the binary rather than about the corpus**, and the
    /// index clock is the only one that can reach it: it is the one whose subject is a build,
    /// and `index-build` is behind a feature the released binary does not carry. Every other
    /// clock measures something a `reports` build can both read and discharge.
    ///
    /// Not [`Due`](Self::Due), which is what it was, and the difference is whether the row can
    /// ever change. A clock nothing available to the reader can discharge is not a clock — it is
    /// a row that reads red on every run forever, which is the shape a reader learns to skip and
    /// the cost is the three clocks beside it. Two derived repositories reached exactly that
    /// state (#1061): one declined the clock to silence it, and one patched a comment into its
    /// config explaining why the row is always red.
    ///
    /// Not [`Unmeasurable`](Self::Unmeasurable) either. That is a gap in a corpus's own
    /// bookkeeping — a date it did not record, a history it does not have — and the repair is
    /// the corpus's. This one is measured exactly: there is no index, this build cannot make
    /// one, and the remedy is an install.
    Unbuildable,
}

impl State {
    fn tag(self) -> &'static str {
        match self {
            Self::Due => "due",
            Self::Ok => "ok",
            Self::Undeclared => "—",
            Self::Declined => "no",
            Self::Unmeasurable => "?",
            Self::Unbuildable => "n/a",
        }
    }
}

/// One source record past its TTL, and the nodes resting on it.
///
/// The catalog clock's row. An expired record nothing cites and one under forty claims are the
/// same count of one, and only the second is this week's work (#2299).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Expired {
    /// Repo-relative path of the entry, as the clock's `detail` names the worst one.
    pub entry: String,
    /// Days past its TTL. Always positive: an entry inside its TTL has no row.
    pub overdue_days: i64,
    /// The nodes citing the entry, repo-relative and sorted — `catalog-audit`'s `cited_by`,
    /// from the same read. Empty when nothing cites it, and serialized either way: a consumer
    /// reads "cited by nothing" as a list of none, not as a key that went missing.
    pub cited_by: Vec<String>,
}

/// One node resting on a node that cites a changed source, and not looked at since that node was.
///
/// The superseded clock's second list (#2874). A row is a candidate for review: that a path
/// reaches a node says it may no longer hold, and not that it does not.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Dependent {
    /// The owed node, repo-relative: the last of [`Self::path`].
    pub node: String,
    /// The changed source, by the name [`Clock::subjects`] gives it.
    pub entry: String,
    /// Days since the commit that recorded the source's new version.
    pub changed_days: i64,
    /// The nodes from the one citing the source to this one, repo-relative. Each rests on the one
    /// before it. The shortest such path, where there are several.
    pub path: Vec<String>,
}

impl Dependent {
    /// The row as one line, owed node first, as each of [`Clock::subjects`] is written.
    fn line(&self) -> String {
        let on: Vec<&str> = self
            .path
            .iter()
            .rev()
            .skip(1)
            .map(|p| {
                p.strip_prefix(".yidam/corpus/")
                    .and_then(|p| p.strip_suffix(".yml"))
                    .unwrap_or(p)
            })
            .collect();
        format!(
            "{} — rests on {}, which cites {}, changed {} day(s) ago",
            self.node,
            on.join(", on "),
            self.entry,
            self.changed_days
        )
    }
}

/// The nodes citing each catalog entry, keyed by the entry's normalized path.
type Citing = std::collections::HashMap<std::path::PathBuf, Vec<String>>;

/// One clock: what it measures, what this corpus said about it, and what it found.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Clock {
    /// Stable identifier. A consumer keys on this; the prose is free to change.
    pub id: &'static str,
    /// The question in the form a person would ask it.
    pub question: &'static str,
    pub state: State,
    /// The declaration that sets this clock's interval, as a reader would write it —
    /// `[due] questions_after`, or `ttl_days` for the one declared per entry. `None` when
    /// this corpus has not set it.
    pub interval: Option<String>,
    /// How many subjects are past the interval — expired sources, unanswered questions,
    /// refs in flight, changed corpus files. Zero on every state but [`State::Due`].
    ///
    /// One case is a count of one rather than of a measurement: an index that was never
    /// built. It is not stale by any number of files, and a corpus that declared the
    /// interval has said it wants one, so the thing owed is the index itself.
    pub overdue: usize,
    /// What was actually measured, whether or not an interval applies.
    pub detail: String,
    /// The command or act that discharges it. `None` when nothing is due.
    pub remedy: Option<String>,
    /// Whether [`Self::remedy`] is a command to run or a judgement to make, as `kind` and
    /// `argv`. Set exactly when `remedy` is — by the same three builders — and absent with it.
    #[serde(flatten)]
    pub actor: Option<Actor>,
    /// The decision record behind a [`State::Declined`] clock, repo-relative. `None` on
    /// every other state.
    ///
    /// A decline prints where to read why it was made, which is the difference between a
    /// corpus that argued itself out of something and one that switched a row off. A
    /// consumer rendering this as a link gives the next reader the argument rather than the
    /// absence of a number.
    pub record: Option<String>,
    /// What is owed, one line each, on a [`State::Due`] clock whose remedy is an act per
    /// subject. Omitted when empty.
    ///
    /// Six clocks fill it: `catalog` (the pinned reads whose file changed), `superseded`,
    /// `asks`, `coverage`, `dates` and `ontology`. For the first five the remedy is an act per
    /// subject, and a count with no names would send a reader to reconstruct from history the
    /// list this read already holds. `ontology` names the classes a review reads first, at most
    /// five, and is one act however many it names. The other clocks name a command that prints
    /// its own list.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub subjects: Vec<String>,
    /// The source records past their TTL, each with the nodes citing it. Omitted when empty.
    ///
    /// Only `catalog` fills it, and beside [`Self::subjects`] rather than in it: those lines
    /// are what `cycle` hands an act as its targets, and on this clock they are the pinned
    /// files to re-read. Most-cited first, then most overdue, then by path — the record forty
    /// claims rest on sorts above the one nothing does.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub expired: Vec<Expired>,
    /// The nodes resting on one that cites a changed source, and not looked at since. Omitted
    /// when empty.
    ///
    /// Only `superseded` fills it, and only where `[due] rests_on` names a relationship. Beside
    /// [`Self::subjects`] rather than in it, since a different commit discharges each. Nearest to
    /// the source first within an entry.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dependents: Vec<Dependent>,
}

impl Clock {
    const INDEX: &'static str = "index";
    const CATALOG: &'static str = "catalog";
    const QUESTIONS: &'static str = "questions";
    pub(crate) const PHASES: &'static str = "phases";
    const SUPERSEDED: &'static str = "superseded";
    const ASKS: &'static str = "asks";
    const COVERAGE: &'static str = "coverage";
    const TEMPLATE: &'static str = "template";
    const DATES: &'static str = "dates";
    const ONTOLOGY: &'static str = "ontology";

    fn new(
        id: &'static str,
        question: &'static str,
        state: State,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            id,
            question,
            state,
            interval: None,
            overdue: 0,
            detail: detail.into(),
            remedy: None,
            actor: None,
            record: None,
            subjects: Vec::new(),
            expired: Vec::new(),
            dependents: Vec::new(),
        }
    }

    /// Every subject an act on this clock would visit, one line each.
    pub(crate) fn targets(&self) -> Vec<String> {
        self.subjects
            .iter()
            .cloned()
            .chain(self.dependents.iter().map(Dependent::line))
            .collect()
    }

    fn at(mut self, interval: impl Into<String>) -> Self {
        self.interval = Some(interval.into());
        self
    }

    fn owing(mut self, overdue: usize, remedy: &str, actor: Actor) -> Self {
        self.overdue = overdue;
        self.remedy = Some(remedy.to_string());
        self.actor = Some(actor);
        self
    }

    /// The line a corpus that has not set this clock should read.
    ///
    /// A remedy on an [`State::Undeclared`] clock, deliberately: the thing to do about a
    /// clock nobody set is to set it, and a report that measured something and then said
    /// nothing about how to act on it is the shape of finding this roadmap keeps closing.
    fn unset(mut self, where_: &str) -> Self {
        self.remedy = Some(format!("declare {where_}"));
        self.actor = Some(Actor::Person);
        self
    }

    /// A remedy on a clock that is owed nothing, which [`Self::owing`] cannot express.
    ///
    /// Separate from `owing` because `overdue` must stay zero: the field is a count of subjects
    /// past an interval, and a build that cannot make an index has no subject to count. The row
    /// still needs a remedy — the act is an install rather than a corpus act, and a report that
    /// named the state and then said nothing about how to leave it is the shape #1061 is about.
    /// Always a person act: what it advises is an install, and a loop installing the binary it
    /// is running under is not a corpus act.
    fn advising(mut self, remedy: &str) -> Self {
        self.remedy = Some(remedy.to_string());
        self.actor = Some(Actor::Person);
        self
    }

    /// What this corpus declined, applied to the clock it declined.
    ///
    /// Three arms, and the two that do not produce a [`State::Declined`] are the ones that
    /// keep this key from being a mute button:
    ///
    /// **An interval wins.** Declaring one is a corpus saying it wants the thing; declining
    /// is a corpus saying it does not. Both at once is a contradiction somebody has to
    /// resolve, and the clock reads as declared — the direction that keeps reporting rather
    /// than the direction that goes quiet — with the contradiction named in the detail.
    ///
    /// **A decline with no record is not a decline.** The key's value names an argument, and
    /// a pointer resolving to nothing is a decline that has rotted: the record was renamed,
    /// or never written. The clock reverts to what it actually is and the remedy says which.
    /// This is `.yidam/lint-baseline.yml`'s property — an entry whose finding no longer
    /// occurs fails rather than lingering — and it is why the record is required at all. A
    /// bare `index = false` could not go stale, because there would be nothing to go stale.
    fn declined(mut self, record: &str, decisions: &Path) -> Self {
        if self.interval.is_some() {
            let _ = write!(
                self.detail,
                "; also declined in `[due.declined]`, which the declared interval contradicts"
            );
            return self;
        }
        let Some(path) = crate::cmd::decisions::find_decision(decisions, record) else {
            let _ = write!(
                self.detail,
                "; declined against `{record}`, which this repository does not hold"
            );
            self.remedy = Some(format!(
                "record `{record}` in .yidam/decisions/, or drop `[due.declined] {}`",
                self.id
            ));
            self.actor = Some(Actor::Person);
            return self;
        };
        self.state = State::Declined;
        self.remedy = None;
        self.actor = None;
        self.record = Some(path);
        self
    }
}

#[derive(Debug, serde::Serialize)]
pub struct DueReport {
    pub clocks: Vec<Clock>,
    /// Clocks past their interval.
    pub due: usize,
    /// Clocks this corpus has not set an interval for.
    ///
    /// Declined clocks are **not** counted here, and that is the count the summary sentence
    /// is about. A corpus that decided against something has not left a clock unset, and
    /// reporting it as one degrades the sentence for the clocks that really are unset.
    pub undeclared: usize,
    /// Clocks this corpus declined in writing, each with a record behind it.
    pub declined: usize,
    /// Keys under `[due.declined]` naming no clock this command reads.
    ///
    /// Reported rather than ignored. A typo here is a decline that silently does nothing,
    /// which is the same failure as a decline whose record went missing, arriving through
    /// the other half of the key.
    pub unknown_declines: Vec<String>,
    pub strict: bool,
    /// Whether the run exits zero. True unless `--strict` and something is due — being owed
    /// is not a failure, and this field exists so a consumer does not infer one.
    pub passed: bool,
}

impl DueReport {
    fn new(clocks: Vec<Clock>, strict: bool) -> Self {
        let due = clocks.iter().filter(|c| c.state == State::Due).count();
        let undeclared = clocks
            .iter()
            .filter(|c| c.state == State::Undeclared)
            .count();
        let declined = clocks.iter().filter(|c| c.state == State::Declined).count();
        Self {
            passed: !strict || due == 0,
            clocks,
            due,
            undeclared,
            declined,
            unknown_declines: Vec::new(),
            strict,
        }
    }

    /// Record the `[due.declined]` keys that named no clock.
    ///
    /// Separate from [`Self::new`] because it is the one thing in this report that cannot be
    /// derived from the clocks: a key naming nothing produces no clock to count.
    fn noting(mut self, unknown: Vec<String>) -> Self {
        self.unknown_declines = unknown;
        self
    }
}

// ── the ten clocks ──────────────────────────────────────────────────────────

/// Is the index built against the corpus as it stands?
///
/// The only clock whose subject is a build rather than a fact about the corpus, and the only
/// one whose absence is itself the finding: an index that was never built cannot be stale,
/// and a repository that declared an interval has said it wants one.
///
/// # Whether this binary can build one is an argument, not something read here
///
/// `can_build` is `cfg!(feature = "vector-read")` at the one call site, and it is passed in for
/// two reasons. The first is that both arms are then unit-testable from the light `reports`
/// build every PR compiles — `ci (cli · full features)` runs on `main` and a Monday cron only,
/// so a behaviour reachable only under `--features vector-read` is verified by intention. That is
/// `retrieve`'s arrangement (#354) applied to the clock.
///
/// The second is the defect itself (#1061). Everything below used to name
/// `yidam index build  (needs the `index` feature)` as the remedy **regardless of whether the
/// running binary has it**, and report [`State::Due`] against a corpus that declared the
/// interval and installed the default build. That row cannot be discharged by anything the
/// reader has: `index-build` refuses in this build, and refusing is correct. Two derived
/// repositories reached it, and neither repaired the index — one declined the clock and one
/// wrote a comment into its config explaining why the row is always red. A clock nothing can
/// discharge is the row that teaches a reader to skip the report, and the three clocks beside
/// it are what that costs.
///
/// **The staleness arm is unchanged, and the asymmetry is deliberate.** A light build cannot
/// *make* an index and can perfectly well *read* one — `stale_nodes` is a `meta.json` and a
/// walk of file times, no feature required — so a corpus holding an index pulled with
/// `yidam vault pull --index` gets the real freshness verdict here, and rebuilding it is an act
/// that really is available: the same route it arrived by. What has no subject in this build is
/// the *absent* index, and that is the only arm that moves.
fn clock_index(root: &Path, after: Option<usize>, can_build: bool) -> Clock {
    const Q: &str = "Is the index built against the corpus as it stands?";
    let data = crate::cmd::index_status_data(root);
    // A property of the build rather than of the corpus, so it is chosen from `can_build` and
    // not written once. The parenthetical was the whole bug: it named the feature and left the
    // reader to work out whether they had it.
    let remedy = match can_build {
        true => "yidam index build",
        false => "cargo install yidam --locked --features vector-read  (this build cannot build one;                   `yidam vault pull --index` fetches one built elsewhere)",
    };
    // Chosen with the remedy and from the same flag. A stale index in a build that cannot make
    // one reaches `owing` below with the install text as its remedy, and calling that a
    // `yidam index build` tool act would hand a loop a command this binary refuses.
    let actor = match can_build {
        true => Actor::tool(ToolAct::IndexBuild),
        false => Actor::Person,
    };

    let measured = match (data.index_present, data.meta_present) {
        (false, _) => "no index has been built".to_string(),
        (true, false) => "index present, carrying no readable meta.json".to_string(),
        (true, true) => format!(
            "built {}, {} corpus file(s) changed since",
            data.built.clone().unwrap_or_default(),
            data.stale_nodes
        ),
    };

    // Read before the interval, and above the `Undeclared` arm, because it is upstream of both:
    // whether this binary can make an index is not a thing a corpus declares, and a corpus that
    // has not declared the interval is the one most in need of being told before it does. The
    // advice `Undeclared` gives — *declare `[due] index_after`* — is what walks a reader of this
    // build into the permanently red row, so under this arm it must not be given.
    //
    // The declared interval is still recorded where there is one. `declined()` reads
    // `interval.is_some()` to find a corpus that declared and declined the same clock, and
    // dropping it here would take that contradiction out of view over a build detail.
    if !can_build && !data.index_present {
        let clock = Clock::new(
            Clock::INDEX,
            Q,
            State::Unbuildable,
            format!("{measured}, and this binary cannot build one"),
        );
        let clock = match after {
            Some(after) => clock.at(format!("[due] index_after = {after}")),
            None => clock,
        };
        return clock.advising(remedy);
    }

    let Some(after) = after else {
        return Clock::new(Clock::INDEX, Q, State::Undeclared, measured)
            .unset("`[due] index_after` in .yidam/config.toml");
    };
    let interval = format!("[due] index_after = {after}");
    if !data.index_present {
        return Clock::new(Clock::INDEX, Q, State::Due, measured)
            .at(interval)
            .owing(1, remedy, actor);
    }
    if !data.meta_present {
        return Clock::new(Clock::INDEX, Q, State::Unmeasurable, measured).at(interval);
    }
    if data.stale_nodes >= after {
        return Clock::new(Clock::INDEX, Q, State::Due, measured)
            .at(interval)
            .owing(data.stale_nodes, remedy, actor);
    }
    Clock::new(Clock::INDEX, Q, State::Ok, measured).at(interval)
}

/// Have any source records aged past what this corpus said they may?
///
/// The interval is read from `[catalog] ttl_days` and each entry's own `ttl_days:`, which is
/// where it already lived. Reading it from a `[due]` key instead would be a second place to
/// set one number.
///
/// **No network, and none is possible from here.** That is true of nine clocks; the
/// template's is the exception, because the releases it counts are cut after the pin and are
/// recorded only at the origin. Every age here is computed from what is
/// recorded — the entry's `retrieved:`, or the commit that last touched its file. An expiry
/// does not claim the upstream changed. It claims nobody has looked.
///
/// **Each expired record carries the nodes citing it**, from `citing` — the read
/// `catalog-audit` reports as `cited_by`. It is asked for only once something has expired, so
/// a corpus with nothing past its TTL walks nothing for this.
fn clock_catalog<'a>(
    read: &Corpus,
    deps: &crate::deps::TonpaConfig,
    default_ttl: Option<u32>,
    today: i64,
    history: &crate::cmd::lint::ttl::History,
    citing: impl FnOnce() -> &'a Citing,
) -> Clock {
    const Q: &str = "Have any source records aged past their TTL?";
    let (root, dir) = (read.root(), read.catalog_dir());
    let sources = read.sources();
    let iso = crate::cmd::export::unix_to_iso(today as u64 * 86_400);
    let committed = history.dates(root, dir);
    let ages = crate::cmd::lint::ttl::ages(
        sources,
        committed,
        default_ttl,
        iso.split('T').next().unwrap_or_default(),
    );

    let pins = crate::cmd::lint::pins::staleness(root, sources, deps);
    let governed = ages.iter().filter(|a| a.ttl_days.is_some()).count();
    if governed == 0 && pins.pinned + pins.unread == 0 {
        return Clock::new(
            Clock::CATALOG,
            Q,
            State::Undeclared,
            format!("{} source(s), none under a TTL", ages.len()),
        )
        .unset(
            "`ttl_days:` on an entry, or `[catalog] ttl_days` in .yidam/config.toml for all \
             of them",
        );
    }

    let mut interval = match (governed, default_ttl) {
        (0, _) => String::new(),
        (_, Some(d)) => format!("[catalog] ttl_days = {d}, and each entry's own"),
        (_, None) => "each entry's own `ttl_days:`".to_string(),
    };
    if pins.pinned + pins.unread > 0 {
        if !interval.is_empty() {
            interval.push_str("; ");
        }
        interval.push_str("a pinned read, when its file (or its `symbol`, built with `symbol-pins`) changes at the \
             reference revision");
    }
    let expired: Vec<&crate::cmd::lint::ttl::Age> =
        ages.iter().filter(|a| a.overdue_days().is_some()).collect();
    let undatable = ages.iter().filter(|a| a.undatable()).count();

    // Reported as its own state rather than folded into the expired count. A corpus that
    // asked to be told when a record aged, and cannot be told, has a gap in its bookkeeping
    // and not a stale source — and calling the second one due would assert something nobody
    // knows. A pin that cannot be compared is the same gap, measured by change.
    let mut measured = format!("{governed} of {} source(s) under a TTL", ages.len());
    if undatable > 0 {
        let _ = write!(
            measured,
            "; {undatable} with no date to measure against{}",
            committed.because()
        );
    }
    if pins.pinned > 0 {
        let _ = write!(measured, "; {} pinned read(s) compared", pins.pinned);
    }
    if pins.unchanged > 0 {
        let _ = write!(
            measured,
            "; {} pinned symbol(s) unchanged in a changed file",
            pins.unchanged
        );
    }
    if pins.unread > 0 {
        let _ = write!(
            measured,
            "; {} pinned read(s) that cannot be compared",
            pins.unread
        );
    }

    let worst = expired
        .iter()
        .max_by_key(|a| a.overdue_days().unwrap_or_default());
    if worst.is_none() && pins.changed.is_empty() {
        let state = match undatable + pins.unread {
            0 => State::Ok,
            _ => State::Unmeasurable,
        };
        return Clock::new(
            Clock::CATALOG,
            Q,
            state,
            format!("none expired; {measured}"),
        )
        .at(interval);
    }

    let mut said = Vec::new();
    if let Some(worst) = worst {
        said.push(format!(
            "{} expired, worst {} day(s) past ({})",
            expired.len(),
            worst.overdue_days().unwrap_or_default(),
            worst.entry
        ));
    }
    if !pins.changed.is_empty() {
        said.push(format!("{} pinned read(s) changed", pins.changed.len()));
    }
    let owed = expired.len() + pins.changed.len();
    let mut clock = Clock::new(
        Clock::CATALOG,
        Q,
        State::Due,
        format!("{}; {measured}", said.join(", ")),
    )
    .at(interval);
    clock.expired = expired_rows(root, &expired, citing);
    if pins.changed.is_empty() {
        return clock.owing(
            owed,
            "yidam propose  (drafts an `open:` against each expired source)",
            Actor::tool(ToolAct::Propose),
        );
    }
    // Not `propose`. A changed pin is owed a re-read, and moving `commit:` without one would
    // discharge it with nobody having read the code.
    let remedy = if expired.is_empty() {
        "re-read each file below, and move its `commit:` to the revision you read"
    } else {
        "re-read each file below and move its `commit:`; `yidam propose` drafts an `open:` \
         against each expired source"
    };
    let mut clock = clock.owing(owed, remedy, Actor::Person);
    clock.subjects = pins.changed.iter().map(|c| c.line()).collect();
    clock
}

/// Each expired entry beside the nodes citing it, most-cited first.
///
/// The key is the one [`crate::cmd::catalog::audit`] looks an entry up by: its absolute path,
/// normalized. An [`Age`](crate::cmd::lint::ttl::Age) names its entry repo-relative, so it is
/// joined to `root` first — looked up as written, every entry would read as cited by nothing.
fn expired_rows<'a>(
    root: &Path,
    expired: &[&crate::cmd::lint::ttl::Age],
    citing: impl FnOnce() -> &'a Citing,
) -> Vec<Expired> {
    if expired.is_empty() {
        return Vec::new();
    }
    let citing = citing();
    let mut rows: Vec<Expired> = expired
        .iter()
        .map(|age| {
            let mut cited_by = citing
                .get(&crate::corpus::normalize(&root.join(&age.entry)))
                .cloned()
                .unwrap_or_default();
            cited_by.sort();
            Expired {
                entry: age.entry.clone(),
                overdue_days: age.overdue_days().unwrap_or_default(),
                cited_by,
            }
        })
        .collect();
    rows.sort_by(|a, b| {
        (b.cited_by.len(), b.overdue_days)
            .cmp(&(a.cited_by.len(), a.overdue_days))
            .then_with(|| a.entry.cmp(&b.entry))
    });
    rows
}

/// How long has a question gone unanswered?
///
/// **The count comes from the working tree, the age from history**, which is
/// `orphan_in_dated`'s arrangement and is deliberate: the questions are the ones a reader
/// would see now, and the clock is `HEAD`, so an uncommitted question is counted and has no
/// age yet.
///
/// The replay is the expensive read here, and it runs only when this corpus declared an
/// interval *and* there is at least one question to date. A corpus that never set the clock
/// pays for a directory walk and nothing else.
fn clock_questions(read: &Corpus, after: Option<usize>) -> Clock {
    let root = read.root();
    const Q: &str = "How long has a question gone unanswered?";
    let Questions {
        owed: open,
        total,
        unanswerable,
    } = open_at_head(read);
    // The excluded figure, named whenever there is one so the clock is never silent about
    // what it left out (RFC-0061 §2.4). At zero the line reads as it always has.
    let tail = match unanswerable {
        0 => String::new(),
        m => format!("; {total} open, {m} unanswerable"),
    };
    // *Owed* only when it differs from *open*: one word, one meaning, on every surface.
    let noun = if unanswerable == 0 { "open" } else { "owed" };

    let Some(after) = after else {
        let line = match unanswerable {
            0 => format!("{total} open question(s)"),
            m => format!("{total} open question(s), {m} unanswerable"),
        };
        return Clock::new(Clock::QUESTIONS, Q, State::Undeclared, line)
            .unset("`[due] questions_after` in .yidam/config.toml");
    };
    let interval = format!("[due] questions_after = {after}");
    if open.is_empty() {
        return Clock::new(
            Clock::QUESTIONS,
            Q,
            State::Ok,
            format!("no {noun} questions{tail}"),
        )
        .at(interval);
    }

    let nodes = open.iter().any(|q| q.record.is_none());
    let classes = open.iter().any(|q| q.record.is_some());
    // Each replay is skipped where nothing it dates is open.
    let node_ages = nodes.then(|| crate::cmd::lint::history::open_question_age(root));
    let class_ages = classes.then(|| crate::cmd::lint::history::class_question_age(root));
    let mut overdue: Vec<(&String, usize)> = open
        .iter()
        .filter_map(|q| {
            let age = match &q.record {
                None => node_ages.as_ref()?.get(&q.file),
                Some(id) => class_ages.as_ref()?.get(&(q.file.clone(), id.clone())),
            };
            age.map(|a| (&q.file, a.commits))
        })
        .filter(|(_, commits)| *commits >= after)
        .collect();
    overdue.sort_by_key(|(_, commits)| std::cmp::Reverse(*commits));

    let Some((node, longest)) = overdue.first() else {
        // Every question is younger than the interval, or is too new to have a committed
        // age. Both are the same answer to the question asked: nothing is owed here.
        return Clock::new(
            Clock::QUESTIONS,
            Q,
            State::Ok,
            format!(
                "{} {noun} question(s), none past {after} commit(s){tail}",
                open.len()
            ),
        )
        .at(interval);
    };

    Clock::new(
        Clock::QUESTIONS,
        Q,
        State::Due,
        format!(
            "{} of {} {noun} question(s) past {after} commit(s), longest {longest} ({node}){tail}",
            overdue.len(),
            open.len()
        ),
    )
    .at(interval)
    // Not `propose`, and the omission is the constitutional line rather than a gap.
    // Deciding a question is answered is a resolution event, and `cmd/sangha.rs` and
    // RFC-0020 both put that outside what a tool may perform.
    .owing(
        overdue.len(),
        "yidam open-questions  (answering one is a resolution event, not a drafted commit)",
        Actor::Person,
    )
}

/// The open questions at HEAD: the owed ones by node, and the two figures the line names.
struct Questions {
    /// Every owed entry. An unanswerable entry is not here (RFC-0061).
    owed: Vec<Owed>,
    /// Every entry `open-questions` lists, terminal or not.
    total: usize,
    /// The entries whose every open claim is terminal.
    unanswerable: usize,
}

/// One owed question, and what its age is looked up by.
struct Owed {
    /// The file it is in, repo-relative.
    file: String,
    /// The id of the record that asks it, for one in a class file. Aged alone, so a question
    /// raised today is not as old as another the class has held for a year.
    record: Option<String>,
}

/// Every node and class record that reads as an open question at HEAD.
///
/// **An unanswerable entry is dropped** (RFC-0061 §2.4): the clock counts and ages only what is
/// owed, and the two figures it drops are carried beside the list so the line can name them.
///
/// `open-questions`' own walk, called rather than reproduced. The remedy this clock prints
/// sends a reader to that command, and a clock counting a set that command does not list
/// would be the third implementation of one predicate this repository has had to consolidate.
/// The near-miss it avoids is small and real: a node whose YAML does not parse still counts
/// there, because the tag is found in its prose.
fn open_at_head(read: &Corpus) -> Questions {
    let listed = crate::cmd::corpus::open_questions_data(read);
    let total = listed.open_questions.len() + listed.class_questions.len();
    let owed: Vec<Owed> = listed
        .open_questions
        .into_iter()
        .filter(|q| q.terminal.unanswerable.is_none())
        .map(|q| Owed {
            file: q.node,
            record: None,
        })
        .chain(listed.class_questions.into_iter().map(|q| Owed {
            file: q.file,
            record: Some(q.id),
        }))
        .collect();
    Questions {
        unanswerable: total - owed.len(),
        owed,
        total,
    }
}

const PHASES_QUESTION: &str = "How long has a bounded inquiry been in flight?";

/// [`clock_phases`] where git could not list the rows, which is not nothing in flight (#3138).
fn clock_phases_unread(why: &str, after: Option<u32>) -> Clock {
    let detail = format!("git could not be asked for the inquiry branches: {why}");
    let clock = |state| Clock::new(Clock::PHASES, PHASES_QUESTION, state, detail);
    match after {
        Some(after) => clock(State::Unmeasurable).at(format!("[due] phases_after = {after}")),
        None => clock(State::Undeclared).unset("`[due] phases_after` in .yidam/config.toml"),
    }
}

/// How long has a bounded inquiry been in flight?
///
/// Reads `yidam phases`' own rows rather than the refs directly, so the two commands cannot
/// disagree about which refs are active. That disagreement is not hypothetical: `status`
/// reported **26 active phases** against a true count of 1 for exactly as long as the
/// classification lived in more than one place (#272).
///
/// **Positions are excluded by construction.** A standing `ma/*` ref is meant to sit ahead
/// of the baseline forever, so asking how long it has been in flight is a category error
/// rather than a stale clock. `phases` already answers that with `state`, and this reads it.
///
/// The rows are passed in so that `cycle`, which reports the same rows as its in-flight half,
/// reads them once (#2261).
fn clock_phases(rows: &[crate::cmd::phases::PhaseRow], after: Option<u32>, today: i64) -> Clock {
    const Q: &str = PHASES_QUESTION;
    let active: Vec<&crate::cmd::phases::PhaseRow> =
        rows.iter().filter(|r| r.is_in_flight()).collect();

    let Some(after) = after else {
        return Clock::new(
            Clock::PHASES,
            Q,
            State::Undeclared,
            format!("{} inquiry ref(s) in flight", active.len()),
        )
        .unset("`[due] phases_after` in .yidam/config.toml");
    };
    let interval = format!("[due] phases_after = {after}");
    if active.is_empty() {
        return Clock::new(Clock::PHASES, Q, State::Ok, "nothing in flight").at(interval);
    }

    // A row whose start date git could not give (`—`) is skipped rather than counted as
    // zero. A ref with no readable history is unmeasured, and reporting it as fresh would
    // be the flattering direction to be wrong in.
    let mut aged: Vec<(&str, i64)> = active
        .iter()
        .filter_map(|r| {
            let started = crate::dates::days_from_civil_str(&r.started)?;
            Some((r.ref_name.as_str(), today - started))
        })
        .collect();
    aged.sort_by_key(|(_, days)| std::cmp::Reverse(*days));

    let unmeasured = active.len() - aged.len();
    let overdue: Vec<&(&str, i64)> = aged.iter().filter(|(_, d)| *d >= after as i64).collect();

    let Some((worst, days)) = overdue.first().copied() else {
        let mut detail = format!("{} in flight, none past {after} day(s)", active.len());
        if unmeasured > 0 {
            let _ = write!(detail, "; {unmeasured} with no readable start date");
        }
        let state = match unmeasured {
            0 => State::Ok,
            _ => State::Unmeasurable,
        };
        return Clock::new(Clock::PHASES, Q, state, detail).at(interval);
    };

    Clock::new(
        Clock::PHASES,
        Q,
        State::Due,
        format!(
            "{} of {} in flight past {after} day(s), longest {days} ({worst})",
            overdue.len(),
            active.len()
        ),
    )
    .at(interval)
    // Neither settling a phase nor abandoning it is a mechanical consequence of a finding,
    // so there is nothing here for `propose` to draft. The remedy names where to look.
    .owing(
        overdue.len(),
        "yidam phases  (settle it, or say why it stands)",
        Actor::Person,
    )
}

/// Does a node cite a source it read before that source's latest version?
///
/// Measured in days from the commit that recorded the version, and the list of what is owed
/// is [`crate::cmd::catalog::superseded`]'s: a node citing the entry, by any of the four forms a
/// citation takes, and not read since. A commit changing the node is a reading unless its verb is
/// operational; `extract` counts, and so does the commit that adds the node (#3269).
///
/// **What this does not claim.** A new digest says the bytes changed, and nothing about
/// whether any claim resting on them did — a feed that re-serialized its whitespace is a new
/// version here. That is the reason this is a clock and not a lint finding: the node is owed a
/// look, and is not wrong.
///
/// **Where `rests_on` names a relationship, the nodes resting on a citing node are owed too**
/// (#2874), until each is read at or after it. Reading `ok` once the citing nodes were
/// revised was a statement about them, and the conclusion drawn from them is the one a reader
/// acts on. With none named, the row is what it was before the key existed.
fn clock_superseded<'a>(
    root: &Path,
    deps: &crate::deps::TonpaConfig,
    after: Option<u32>,
    rests_on: &[String],
    today: i64,
    history: &crate::cmd::lint::ttl::History,
    cites: impl FnOnce() -> &'a crate::cmd::catalog::superseded::Cites,
) -> Clock {
    const Q: &str = "Does a node cite a source it read before its latest version?";
    let read = crate::cmd::catalog::superseded::read(root, deps, history, cites);
    let nodes: usize = read.superseded.iter().map(|s| s.nodes.len()).sum();
    let resting: usize = read.superseded.iter().map(|s| s.dependents.len()).sum();

    let mut measured = match read.versioned {
        0 => "no source holds a second version".to_string(),
        _ => format!(
            "{nodes} node(s) cite {} of {} source(s) from before its latest version",
            read.superseded
                .iter()
                .filter(|s| !s.nodes.is_empty())
                .count(),
            read.versioned
        ),
    };
    // Only beside a source that changed: with none, nothing was walked and the line is the one a
    // corpus without the key reads.
    if read.versioned > 0 && !rests_on.is_empty() {
        let named: Vec<String> = rests_on.iter().map(|r| format!("`{r}`")).collect();
        let _ = write!(
            measured,
            "; {resting} node(s) rest on a citing one by {}, not read since",
            named.join(", ")
        );
    }
    if !read.unknown.is_empty() {
        let names: Vec<String> = read.unknown.iter().map(|r| format!("`{r}`")).collect();
        let _ = write!(
            measured,
            "; `rests_on` names {}, which no class declares and no link carries",
            names.join(", ")
        );
    }
    // Said rather than folded into zero. A clone that cannot see an entry's history has not
    // shown that nothing is owed, and a count that silently excluded it would.
    if read.unread > 0 {
        let _ = write!(
            measured,
            "; {} with no readable history to measure against",
            read.unread
        );
    }

    let Some(after) = after else {
        return Clock::new(Clock::SUPERSEDED, Q, State::Undeclared, measured)
            .unset("`[due] superseded_after` in .yidam/config.toml");
    };
    let interval = format!("[due] superseded_after = {after}");

    let mut overdue: Vec<(&crate::cmd::catalog::superseded::Superseded, i64)> = read
        .superseded
        .iter()
        .map(|s| (s, today - s.day))
        .filter(|(_, days)| *days >= after as i64)
        .collect();
    overdue.sort_by_key(|(s, days)| (std::cmp::Reverse(*days), s.entry.clone()));

    let Some((worst, days)) = overdue.first().copied() else {
        // A misspelt relationship walks nothing, so a clean row over one has not shown that
        // nothing rests there.
        let state = match read.unread + read.unknown.len() {
            0 => State::Ok,
            _ => State::Unmeasurable,
        };
        let detail = match nodes + resting {
            0 => measured,
            _ => format!("none past {after} day(s); {measured}"),
        };
        return Clock::new(Clock::SUPERSEDED, Q, state, detail).at(interval);
    };

    let subjects: Vec<String> = overdue
        .iter()
        .flat_map(|(s, days)| {
            s.nodes.iter().map(move |n| {
                format!(
                    "{n} — {} changed {days} day(s) ago, to {}",
                    s.entry, s.version
                )
            })
        })
        .collect();
    let dependents: Vec<Dependent> = overdue
        .iter()
        .flat_map(|(s, days)| {
            s.dependents.iter().map(move |path| Dependent {
                node: path.last().cloned().unwrap_or_default(),
                entry: s.entry.clone(),
                changed_days: *days,
                path: path.clone(),
            })
        })
        .collect();
    let owed = subjects.len() + dependents.len();
    let remedy = match (subjects.is_empty(), dependents.is_empty()) {
        (_, true) => {
            "re-read the source, and commit to each node below under a verb that is not \
             operational, or `extract:`"
        }
        (false, false) => {
            "re-read the source, and commit to each node below that cites it; then to each that \
             rests on one, in the same commit or a later one. An operational verb other than \
             `extract:` does not count"
        }
        (true, false) => {
            "re-read each node below against the one it rests on, and commit to it under a verb \
             that is not operational, or `extract:`"
        }
    };
    let mut clock = Clock::new(
        Clock::SUPERSEDED,
        Q,
        State::Due,
        format!(
            "{owed} node(s) past {after} day(s), longest {days} ({}); {measured}",
            worst.entry
        ),
    )
    .at(interval)
    // Not `propose`. Whether a claim survives a new edition is the judgement the version
    // asks for, and a drafted `open:` on the node would discharge the clock without
    // anybody having made it.
    .owing(owed, remedy, Actor::Person);
    clock.subjects = subjects;
    clock.dependents = dependents;
    clock
}

/// Has a corpus this repository depends on moved past the pin a question to it was asked at?
///
/// An ask is a question addressed to another corpus (#1467), and it goes stale in one way: the
/// far side moves, may have answered it, and nobody here looks. The consumer that reported
/// this kept 41 drafts in a hand-made outbox, and 26 of the 40 it tabulated had been answered
/// upstream with nothing on this side saying so.
///
/// **Measured in days from the re-pin**, not from the far side's commit. This repository
/// starts reading the far side's new answers when it moves its own pin, and that is a commit
/// here, which the lock's history dates. A pin read only from the declaration, or from a lock
/// nobody has committed, has no date; it is owed at `asks_after = 0` and unmeasurable past it.
///
/// An ask whose pin still matches is owed nothing, however old: it is waiting on the far side,
/// and there is nothing new to read.
fn clock_asks(
    root: &Path,
    deps: &crate::deps::TonpaConfig,
    after: Option<u32>,
    today: i64,
) -> Clock {
    const Q: &str = "Has a corpus moved past the pin a question to it was asked at?";
    let open: Vec<crate::asks::Ask> = crate::asks::read(root)
        .into_iter()
        .filter(crate::asks::Ask::is_open)
        .collect();
    let pins = crate::asks::pins(root, deps);

    let mut moved: Vec<(&crate::asks::Ask, &crate::asks::Pinned)> = Vec::new();
    let mut unpinned = 0usize;
    for ask in &open {
        // An ask with no package, an undeclared one, or no pin of its own is `lint`'s finding
        // (`ask-unresolved`, `ask-malformed`) and not a reading here.
        let (Some(package), Some(asked)) = (ask.package.as_deref(), ask.header.pin.as_deref())
        else {
            continue;
        };
        match pins.by_name.get(package) {
            None => {}
            Some(None) => unpinned += 1,
            Some(Some(pinned)) if !crate::asks::same_commit(asked, &pinned.commit) => {
                moved.push((ask, pinned))
            }
            Some(Some(_)) => {}
        }
    }

    let mut measured = match open.len() {
        0 => "no open asks".to_string(),
        n => format!(
            "{n} open ask(s), {} read against a pin since moved",
            moved.len()
        ),
    };
    // Said rather than folded into the count: an ask to a dependency read live from a
    // sibling's working tree has nothing to have moved past.
    if unpinned > 0 {
        let _ = write!(measured, "; {unpinned} to a dependency with no pin");
    }
    // Said rather than folded into the count, as a pinned read that cannot be compared is. The
    // lock's read stays best-effort (#1657), and a count over a lock it could not read is wrong
    // in a known direction, so the line names the file and the direction (#1665). With no open
    // ask there is no count for it to be wrong about. `tonpa.toml` is not best-effort: the
    // clocks are not read beside one that does not load (#2009).
    let unread = pins.unread.as_deref().filter(|_| !open.is_empty());
    if let Some(file) = unread {
        let _ = write!(
            measured,
            "; could not read {file}, so each pin is the declared `rev`; `yidam doctor` says why"
        );
    }

    let Some(after) = after else {
        return Clock::new(Clock::ASKS, Q, State::Undeclared, measured)
            .unset("`[due] asks_after` in .yidam/config.toml");
    };
    let interval = format!("[due] asks_after = {after}");

    let mut undated = 0usize;
    let mut overdue: Vec<(&crate::asks::Ask, &crate::asks::Pinned, i64)> = Vec::new();
    for (ask, pinned) in &moved {
        match pinned.since.map(|day| today - day) {
            Some(days) if days >= after as i64 => overdue.push((ask, pinned, days)),
            Some(_) => {}
            // A move with no date is still a move, and a corpus that asked to be told on the
            // day of one is owed it now.
            None if after == 0 => overdue.push((ask, pinned, 0)),
            None => undated += 1,
        }
    }
    overdue.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.rel.cmp(&b.0.rel)));

    let Some(&(_, _, longest)) = overdue.first() else {
        // A clean count over a lock it could not read is not a clean clock.
        let state = match (undated, unread) {
            (0, None) => State::Ok,
            _ => State::Unmeasurable,
        };
        let detail = match (moved.len(), undated) {
            (0, _) => measured,
            (_, 0) => format!("none past {after} day(s); {measured}"),
            (_, u) => format!("{u} re-pinned on a date git cannot give; {measured}"),
        };
        return Clock::new(Clock::ASKS, Q, state, detail).at(interval);
    };

    let subjects: Vec<String> = overdue
        .iter()
        .map(|(ask, pinned, days)| {
            format!(
                "{} — asked at {}, {} re-pinned to {} {days} day(s) ago",
                ask.rel,
                ask.header.pin.as_deref().unwrap_or_default(),
                ask.package.as_deref().unwrap_or_default(),
                pinned.commit.get(..12).unwrap_or(&pinned.commit),
            )
        })
        .collect();
    let mut clock = Clock::new(
        Clock::ASKS,
        Q,
        State::Due,
        format!(
            "{} ask(s) past {after} day(s), longest {longest}; {measured}",
            subjects.len()
        ),
    )
    .at(interval)
    // Not `propose`. Whether the far side answered is a reading of its new text, and a
    // drafted edit to the header would discharge the clock without anybody having read it.
    .owing(
        subjects.len(),
        "read each ask below against its corpus at the new pin, then mark it `answered` or move its `pin:`",
        Actor::Person,
    );
    clock.subjects = subjects;
    clock
}

/// Is every member of a declared universe covered by an instance? See [`coverage`].
///
/// The TTL read is the catalog clock's, called rather than restated: a universe's source is
/// stale exactly when that clock would call it expired, and two answers to "is this entry past
/// its TTL" would be the same predicate in two places. The walk and the TTL read happen only
/// when a universe is declared.
fn clock_coverage(
    read: &Corpus,
    deps: &crate::deps::TonpaConfig,
    decls: &[crate::config::CoverageConfig],
    default_ttl: Option<u32>,
    today: i64,
    history: &crate::cmd::lint::ttl::History,
    cache: Option<&crate::vault::Cache>,
) -> Clock {
    if decls.is_empty() {
        return coverage::clock(&[]);
    }
    let (root, dir) = (read.root(), read.catalog_dir());
    let sources = read.sources();
    let iso = crate::cmd::export::unix_to_iso(today as u64 * 86_400);
    let ages = crate::cmd::lint::ttl::ages(
        sources,
        history.dates(root, dir),
        default_ttl,
        iso.split('T').next().unwrap_or_default(),
    );
    // A pinned registry has no TTL: it is stale when its file changed after the read
    // (RFC-0051 §6), which is the catalog clock's §4 comparison, called rather than restated.
    let pins = crate::cmd::lint::pins::staleness(root, sources, deps);
    let stale = |rel: &str| -> Option<String> {
        if let Some(changed) = pins.changed.iter().find(|c| c.entry == rel) {
            return Some(format!("{} — stale coverage, not zero gap", changed.line()));
        }
        let age = ages.iter().find(|a| a.entry == rel)?;
        let over = age.overdue_days()?;
        Some(format!(
            "its source is {over} day(s) past its TTL — stale coverage, not zero gap"
        ))
    };
    let universes: Vec<coverage::Universe> = decls
        .iter()
        .map(|d| coverage::read_universe(root, deps, d, read.nodes(), &stale, cache))
        .collect();
    coverage::clock(&universes)
}

// ── assembly ──────────────────────────────────────────────────────────────────

/// Read every clock against `root`.
///
/// `today` is passed rather than read, so a report over a fixture is the same report
/// tomorrow. Five of these clocks count days, and a wall-clock feature whose own tests depend
/// on the day they run is the failure the argument in `lint::today_iso` describes.
/// A decline is applied **after** the clock is read, never instead of reading it, so a
/// declined clock still reports what it measured. That is [`State::Undeclared`]'s rule and it
/// matters more here: a corpus that declined an index and later wants to revisit that is
/// exactly the reader who needs the number the decline is about.
///
/// **An error, and the only one, where `.yidam/tonpa.toml` does not load** (#2009). Four clocks
/// read the dependencies it declares: catalog, superseded and coverage resolve a pin's `repo:`
/// through it, and asks compares each open ask with the pin it declares. Read as declaring
/// nothing, those pins counted as unread, and an entry that had changed since its pin went
/// from owed to `?`, which is not `due` and so passed `--strict`. Nothing is owed or not owed
/// beside a file nobody can read, so no clock is reported: the error is the one line
/// [`crate::deps::load_config`] gives `lint` (#1616) and the readers of the dependency set
/// (#2003). It is loaded once, here, and handed to each clock, so no clock can answer for a
/// file this did not read. A missing file is not an error: it declares nothing.
pub(crate) fn read_clocks(
    read: &Corpus,
    cfg: &crate::config::YidamConfig,
    today: i64,
    env: &crate::env::Env,
) -> Result<Vec<Clock>> {
    read_clocks_with(read, cfg, today, env, |root, origin| {
        template::list_releases(root, origin, env)
    })
}

/// [`read_clocks`], with the template clock's one network read passed in, so a test reads a
/// listing it wrote and never an origin.
pub(crate) fn read_clocks_with(
    read: &Corpus,
    cfg: &crate::config::YidamConfig,
    today: i64,
    env: &crate::env::Env,
    list: impl FnOnce(&Path, &str) -> Option<String>,
) -> Result<Vec<Clock>> {
    let phases = crate::cmd::phases::collect_phases(read.root()).map_err(|why| why.to_string());
    let phases = phases.as_deref().map_err(String::as_str);
    read_clocks_given(read, cfg, today, env, list, phases, &Default::default())
}

/// [`read_clocks`], over phase rows the caller already read.
///
/// For `cycle`, whose in-flight half is the same rows: reading them once there and once here
/// was half of what the phases read cost a `cycle` (#2261). `origin` says whether the template
/// clock asks the origin now or reads what a hook kept (#2257). The catalog history is the same
/// kind of thing: `cycle`'s lint half dates the catalog too, from the same `history` (#2256).
pub(crate) fn read_clocks_with_phases(
    read: &Corpus,
    cfg: &crate::config::YidamConfig,
    today: i64,
    env: &crate::env::Env,
    phases: Result<&[crate::cmd::phases::PhaseRow], &str>,
    origin: TemplateRead,
    history: &crate::cmd::lint::ttl::History,
) -> Result<Vec<Clock>> {
    read_clocks_given(
        read,
        cfg,
        today,
        env,
        |root, url| origin.list(root, url, env),
        phases,
        history,
    )
}

fn read_clocks_given(
    read: &Corpus,
    cfg: &crate::config::YidamConfig,
    today: i64,
    env: &crate::env::Env,
    list: impl FnOnce(&Path, &str) -> Option<String>,
    phases: Result<&[crate::cmd::phases::PhaseRow], &str>,
    history: &crate::cmd::lint::ttl::History,
) -> Result<Vec<Clock>> {
    // One corpus for every clock that reads it, which is the caller's (#2701).
    let root = read.root();
    let deps = crate::deps::load_config(&crate::paths::tonpa_config_path(root))?;
    let decisions = crate::paths::yidam_decisions_dir(root);
    // The config is the caller's, loaded strictly: the TTL the catalog and coverage clocks
    // read is the one it holds, and no clock reads the file again on its own (#2318).
    let ttl = cfg.catalog.ttl_days;
    let cfg = &cfg.due;
    // Two clocks ask which nodes cite an entry, and the answer is one walk of the corpus.
    // Read on the first that needs it, and by neither where nothing has expired and no entry
    // holds a second version.
    let cited = std::cell::OnceCell::new();
    let cites =
        || cited.get_or_init(|| crate::cmd::catalog::superseded::Cites::read(read, &cfg.rests_on));
    let mut clocks = vec![
        // The one place the build fact is read. See [`clock_index`] for why it is an argument
        // and not a `cfg!` inside the function.
        clock_index(root, cfg.index_after, cfg!(feature = "vector-read")),
        clock_catalog(read, &deps, ttl, today, history, || &cites().by_entry),
        clock_questions(read, cfg.questions_after),
        match phases {
            Ok(rows) => clock_phases(rows, cfg.phases_after, today),
            Err(why) => clock_phases_unread(why, cfg.phases_after),
        },
        clock_superseded(
            root,
            &deps,
            cfg.superseded_after,
            &cfg.rests_on,
            today,
            history,
            cites,
        ),
        clock_asks(root, &deps, cfg.asks_after, today),
        // The cache is the machine's, resolved from the environment passed in, so a
        // test reads a scratch directory and never a developer's real one. A cache that cannot
        // be located reads every universe as unfetched, which is what it is.
        clock_coverage(
            read,
            &deps,
            &cfg.coverage,
            ttl,
            today,
            history,
            crate::vault::Cache::resolve(env).ok().as_ref(),
        ),
    ];
    // Absent, not undeclared, where there is no `.yidam.toml`: no pin, so no subject.
    clocks.extend(template::clock(
        root,
        cfg.template_after,
        cfg.declined.contains_key(Clock::TEMPLATE),
        list,
    ));
    // After the row that may be absent, so the eight before them keep their order.
    clocks.push(dates::clock(read, &cfg.dates, today));
    clocks.push(ontology::clock(read, cfg.ontology_after));
    Ok(clocks
        .into_iter()
        .map(|c| match cfg.declined.get(c.id) {
            Some(record) => c.declined(record, &decisions),
            None => c,
        })
        .collect())
}

/// `[due.declined]` keys that name no clock, in the order the config declared them.
fn unknown_declines(cfg: &crate::config::DueConfig, clocks: &[Clock]) -> Vec<String> {
    cfg.declined
        .keys()
        .filter(|k| !clocks.iter().any(|c| c.id == k.as_str()))
        .cloned()
        .collect()
}

/// The most subjects one clock lists in the text report. JSON carries every one.
pub(crate) const SUBJECTS_SHOWN: usize = 20;

/// `yidam due`. Read-only, offline but for the template clock's one `ls-remote`, and exits zero however much is owed unless `--strict`.
///
/// An error and no report beside a `.yidam/config.toml` or `.yidam/tonpa.toml` that does not
/// load: see [`read_clocks`].
pub fn due(
    root: Option<&std::path::Path>,
    strict: bool,
    format: crate::report::Format,
) -> Result<()> {
    let root = crate::paths::resolve_root(root)?;
    require_yidam_repo(&root)?;
    let at = crate::corpus::Invocation::new(root.clone(), crate::config::Config::at(&root));
    let cfg = at.config().strict()?;
    let clocks = read_clocks(
        at.corpus(),
        cfg,
        crate::dates::today_days(),
        &crate::env::Env::process(),
    )?;
    let unknown = unknown_declines(&cfg.due, &clocks);
    let report = DueReport::new(clocks, strict).noting(unknown);
    let passed = report.passed;

    crate::report::gate(&root, format, report, passed, |r| {
        println!("{}", render(r, &root))
    })
}

/// The text report.
///
/// The closing sentence is not decoration. A reader who has just been shown five lines with
/// counts on them will reach for the reading they already have — that a report with numbers
/// in it is a list of problems — and this report's whole argument is that it is not one.
pub(crate) fn render(report: &DueReport, root: &Path) -> String {
    let mut out = format!("yidam due — {}\n\n", root.display());
    for c in &report.clocks {
        let _ = writeln!(out, "  {:<5} {:<10} {}", c.state.tag(), c.id, c.detail);
        // Shown where it is owed, and on an unset clock — where the thing to do is to set
        // it. Printing one under every line is how a report becomes something people skim.
        if let Some(remedy) = &c.remedy {
            // `Unbuildable` is here for the reason the other two are: it is a row with
            // something to do about it. The act is an install rather than a corpus act, which
            // is exactly why it has to be printed — the reader of that row is otherwise left
            // to infer from a state tag that their binary is the thing in the way.
            if matches!(c.state, State::Due | State::Undeclared | State::Unbuildable) {
                let _ = writeln!(out, "  {:<5} {:<10} → {remedy}", "", "");
            }
        }
        // Capped in text, never in JSON. A coverage gap is counted in the hundreds — the report
        // that asked for that clock measured 1,530 — and a terminal full of bill numbers buries
        // the rows beside it. The count is on the row already; the full list is a request.
        for subject in c.subjects.iter().take(SUBJECTS_SHOWN) {
            let _ = writeln!(out, "  {:<5} {:<10}   {subject}", "", "");
        }
        if c.subjects.len() > SUBJECTS_SHOWN {
            let _ = writeln!(
                out,
                "  {:<5} {:<10}   … and {} more (`--format json` lists every one)",
                "",
                "",
                c.subjects.len() - SUBJECTS_SHOWN
            );
        }
        // Capped apart from the subjects, so a long list of citing nodes does not hide that
        // anything rests on them.
        for row in c.dependents.iter().take(SUBJECTS_SHOWN) {
            let _ = writeln!(out, "  {:<5} {:<10}   {}", "", "", row.line());
        }
        if c.dependents.len() > SUBJECTS_SHOWN {
            let _ = writeln!(
                out,
                "  {:<5} {:<10}   … and {} more resting on those (`--format json` lists every one)",
                "",
                "",
                c.dependents.len() - SUBJECTS_SHOWN
            );
        }
        // After the pinned files, which are the lines the remedy's "each file below" means.
        // A count and not the names: one record can sit under forty nodes, and the row's job
        // is to say which expiry is work. The names are a request, as every list here is.
        for row in c.expired.iter().take(SUBJECTS_SHOWN) {
            let cited = match row.cited_by.len() {
                0 => "nothing".to_string(),
                n => format!("{n} node(s)"),
            };
            let _ = writeln!(
                out,
                "  {:<5} {:<10}   {} — {} day(s) past, cited by {cited}",
                "", "", row.entry, row.overdue_days
            );
        }
        if c.expired.len() > SUBJECTS_SHOWN {
            let _ = writeln!(
                out,
                "  {:<5} {:<10}   … and {} more (`--format json` lists every one)",
                "",
                "",
                c.expired.len() - SUBJECTS_SHOWN
            );
        }
        // A decline prints where to read why. Without it the row says only that somebody
        // switched a clock off, which is the reading this state exists to prevent.
        if let Some(record) = &c.record {
            let _ = writeln!(out, "  {:<5} {:<10} → declined in {record}", "", "");
        }
    }
    out.push('\n');

    let head = match report.due {
        0 => "Nothing is due.".to_string(),
        n => format!("{n} clock(s) due."),
    };
    let unset = match report.undeclared {
        0 => String::new(),
        // The keys, not a document. `docs` is in `NOT_INHERITED`, so `yidam clone` withholds
        // the directory: a derived repository following a `docs/...` pointer lands in its own
        // documentation tree and reads the miss as a file it failed to write. The per-clock
        // `remedy` lines already name the key; only this summary reached for a path.
        n => format!(
            " {n} clock(s) have no interval declared and can never come due — declare them \
             in .yidam/config.toml under [due]."
        ),
    };
    // Said, rather than left to the em-dash column. A corpus that argued itself out of
    // something has a report that states the decision, which is the whole of what this
    // sentence is for.
    let declined = match report.declined {
        0 => String::new(),
        n => format!(" {n} clock(s) declined, each against a record in .yidam/decisions/."),
    };
    // Stated on every run, including the quiet one. It is the sentence that keeps this
    // report from being read as a second `doctor`, and a reader who only ever sees the clean
    // run is exactly the reader who needs to be told what the clean run means.
    let line = match (report.due, report.strict) {
        (0, _) => "Nothing here is wrong either — `yidam doctor` is the report that answers \
                   that."
            .to_string(),
        (_, false) => "None of this is a defect. Being owed is not being broken; `yidam \
                       doctor` answers what is wrong."
            .to_string(),
        (_, true) => "None of this is a defect — `--strict` is exiting nonzero on what is \
                      owed, because you asked it to."
            .to_string(),
    };
    let _ = write!(out, "{head}{unset}{declined}\n{line}");
    // Last, because it is about the configuration rather than about what is owed, and a
    // reader who has one is reading a key that is doing nothing.
    if !report.unknown_declines.is_empty() {
        let names: Vec<&str> = report.clocks.iter().map(|c| c.id).collect();
        let _ = write!(
            out,
            "\n\n`[due.declined]` names no clock called {} — the clocks are {}.",
            report
                .unknown_declines
                .iter()
                .map(|k| format!("`{k}`"))
                .collect::<Vec<_>>()
                .join(", "),
            names.join(", ")
        );
    }
    out
}

/// `yidam due`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct DueArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Exit nonzero when a clock is due. For a cron or CI job that wants a signal.
    #[arg(long)]
    strict: bool,
    #[command(flatten)]
    format: crate::cmd::FormatArg,
}

impl DueArgs {
    /// Run `yidam due` as these arguments ask.
    pub fn run(self) -> Result<()> {
        due(self.root.as_deref(), self.strict, self.format.value)
    }
}

mod coverage;
mod dates;
mod ontology;
pub(crate) mod template;

pub(crate) use template::Origin as TemplateRead;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod args_tests {
    use clap::Parser;
    use std::path::Path;

    use super::DueArgs;

    #[derive(Parser)]
    struct DueArgsHarness {
        #[command(flatten)]
        args: DueArgs,
    }

    fn due_args(argv: &[&str]) -> Result<DueArgs, clap::Error> {
        DueArgsHarness::try_parse_from(std::iter::once("due").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn due_bare_reads_here_as_text_and_is_not_strict() {
        let a = due_args(&[]).unwrap();
        assert!(a.root.as_deref().is_none());
        assert!(!a.strict);
        assert!(!a.format.value.is_json());
    }

    #[test]
    fn due_flags_land_in_their_own_fields() {
        let a = due_args(&["--format", "json", "--strict", "--root", "there"]).unwrap();
        assert_eq!(a.root.as_deref(), Some(Path::new("there")));
        assert!(a.strict);
        assert!(a.format.value.is_json());
    }

    #[test]
    fn due_strict_takes_no_value() {
        let e = due_args(&["--strict=true"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::TooManyValues);
    }

    #[test]
    fn due_refuses_a_format_it_does_not_have() {
        let e = due_args(&["--format", "yaml"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::InvalidValue);
    }
}
