//! `yidam bench` — the paper's cost claim, measured against a goal set the repository owns.
//!
//! `docs/research/system` argues that ontological anchoring converts O(*n*) scan into
//! O(depth) lookup. This command is the executable for that claim: for each goal in
//! `.yidam/bench/goals.yml` it resolves the same question twice — once by **flat
//! retrieval**, once by **anchored traversal** — and reports precision and recall at a
//! fixed budget beside what each arm cost.
//!
//! # Why precision, and not cost alone
//!
//! The measurement this command was first specified to make would have been vacuous. Under
//! top-*k* retrieval the blind cost is `k × tokens-per-candidate` — **constant in N** — so
//! both arms plot flat against corpus size and the ratio reports the `k` we chose rather
//! than anything about the ontology. O(*n*) is real against a *full-scan* arm and against
//! nothing else.
//!
//! So against a fixed-*k* baseline the honest claim is **precision at fixed budget**: does
//! anchored traversal reach the *right* nodes where top-*k* reaches merely five? That is
//! why every goal carries an exhaustive `expect` set, and why this command scores rather
//! than only counting tokens.
//!
//! # Why the flat arm is not re-implemented here
//!
//! #264 requires the flat arm to be *"the retrieval `serve --mcp` performs today,
//! unmodified"*. So it is dispatched through [`crate::cmd::serve::tools::call`] by name,
//! envelope and all, rather than by calling anything this module owns. Unwrapping the MCP
//! content envelope costs five lines and buys the guarantee: if the server's retrieval
//! changes, this arm changes with it, and there is no second implementation to drift.
//!
//! # Why it refuses instead of degrading
//!
//! `retrieve` has two bodies. With a local vector index it fuses cosine and keyword rankings
//! by reciprocal rank (#1672); without one, it is keyword matching alone and reports
//! `degraded: true`. **Beating keyword
//! search proves nothing about RAG**, and a bench summary printing a token count would not
//! surface the flag. `yidam query` degrades and says so; a measurement refuses. The test is
//! on the retrieval state rather than on the compiled feature, because a full build with no
//! index built is in exactly the same position.
//!
//! # `--keyword`: the keyword arm, measured on purpose
//!
//! The refusal stops a keyword number passing for a retrieval one. It also left keyword search
//! with no number at all, so fusing it into `retrieve` (#1672) was a preference. `--keyword`
//! is the measurement: every arm that resolves text runs on keyword search, index or not, and
//! needs no model. The report says `retrieval: keyword` and the text says it on its first
//! line, so the number cannot be read as the index's.
//!
//! It is a measurement and not a gate: it exits zero whatever it scores. No baseline is
//! written for this run, and `--scaling`'s is the only one there is, so the two flags refuse
//! each other. Comparing the arms stays a manual run, with and without the flag, on an
//! indexed corpus.

//!
//! # Negative goals
//!
//! Some questions are answered correctly by "the corpus has nothing", and an agent that is
//! handed five nodes for one of them has been misled. A goal set that can only ask answerable
//! questions never measures that (#1907).
//!
//! A negative goal carries `expect_absent` with one of the query engine's absence codes, and
//! no `expect`. The anchored arm passes when it returns nothing **and** gives that code: an
//! empty answer has eight causes, and a misspelled relationship must not pass for an
//! unauthored one. The flat arm passes when `retrieve` returns nothing. On the index route it
//! returns the nearest nodes for any question, so there it has no verdict rather than a
//! failing one, and no score threshold is invented here to give it one. Under `--keyword` a
//! term match is a claim, and nodes returned are a fail.
//!
//! These goals have no answer set, so they have no precision or recall. They are in none of
//! the means and are counted on a line of their own, which is absent when a goal set has none.

pub(crate) mod args;
pub mod on_disk;
pub mod questions;
pub mod scaling;

use anyhow::{bail, Result};
use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::cmd::serve::{tools, ServerState};
use crate::paths::yidam_bench_dir;

pub const GOALS_FILE: &str = "goals.yml";

/// The goal-set format this build understands.
///
/// Checked rather than ignored, for the reason `report.rs` gives about `FORMAT_VERSION`: a
/// benchmark that mis-reads a newer goal set produces numbers rather than an error, and
/// numbers are believed.
pub const GOALS_VERSION: u32 = 1;

/// The lower end of the range `docs/research/system` claims for focused scan: "one to two
/// orders of magnitude cheaper than blind scan".
///
/// Used only to tell a reader whether the corpus in front of them could show that effect at
/// all. A corpus whose class-narrowing ceiling is below this cannot reach the claim by
/// arithmetic, whatever the traversal does.
pub(crate) const CLAIMED_NARROWING_FLOOR: f64 = 10.0;

// ── the goal set ──────────────────────────────────────────────────────────────

/// One benchmark goal, as the repository committed it.
///
/// Deserialized permissively — an unknown field is ignored rather than fatal, because the
/// goal set is authored by hand and a benchmark that refuses to run over a file with a
/// typo'd comment key is a benchmark nobody runs.
#[derive(Debug, serde::Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Goal {
    pub id: String,
    #[serde(default)]
    pub question: String,
    /// `traversal`, `filter`, or `unanchorable`. Read for the report; not branched on, so a
    /// corpus may coin another without this command rejecting its goal set.
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub hops: Option<usize>,
    /// The query the anchored arm runs, or `None` when the ontology cannot express the goal.
    #[serde(default)]
    pub anchored: Option<String>,
    #[serde(default)]
    pub anchored_omitted_because: Option<String>,
    /// The text handed to `retrieve`, or `None` when retrieval cannot pose the question.
    #[serde(default)]
    pub flat: Option<String>,
    #[serde(default)]
    pub flat_omitted_because: Option<String>,
    /// **Exhaustive**: the complete set of nodes a correct answer contains, so recall is
    /// computable and an arm cannot score well by returning everything.
    ///
    /// Empty on a negative goal, and only there: [`parse_goals`] refuses a goal that has
    /// neither this nor `expect_absent`.
    #[serde(default)]
    pub expect: Vec<String>,
    /// The absence the corpus is expected to report, on a **negative goal** — a question whose
    /// correct answer is that the corpus has nothing (#1907).
    ///
    /// One of the query engine's codes ([`crate::cmd::query::absence::CODES`]), named rather
    /// than implied: an empty answer has eight causes, and a goal that accepted any of them
    /// would pass on a misspelled relationship as readily as on an unauthored one.
    #[serde(default)]
    pub expect_absent: Option<String>,
    #[serde(default)]
    pub why: String,
    /// Where this goal came from, when it was not pre-registered — the change that made it
    /// answerable, as `#717`.
    ///
    /// The goal set's first integrity rule is that the goals are fixed before any result is
    /// visible, because a goal set chosen after seeing the results measures the chooser. A
    /// goal written afterwards is not thereby worthless — it is a real measurement,
    /// differently sourced — but a reader of the *report* has to be able to discount it, and
    /// before this field the distinction lived in a YAML comment that `bench` could not see.
    ///
    /// Absent means pre-registered, which is every goal written before the field existed. The
    /// reason absence cannot mean *added later* is the one `required:` and `prose:` record: a
    /// corpus written before the field could not have said.
    #[serde(default)]
    pub added_after: Option<String>,
}

impl Goal {
    /// Whether this goal's numbers may be folded into a headline ratio.
    ///
    /// A goal one arm cannot express is a category difference, not a cost difference.
    /// Averaging it in would be the strawman comparison #264 forbids; dropping it would
    /// hide a real finding. So it is reported, and excluded from the mean.
    ///
    /// A negative goal is the same kind of difference: it has no answer set, so it has no
    /// precision or recall to average. It is scored pass or fail and counted on its own.
    pub fn counts_toward_ratio(&self) -> bool {
        self.expect_absent.is_none() && self.anchored.is_some() && self.flat.is_some()
    }
}

#[derive(Debug, serde::Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct GoalSet {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub corpus: String,
    pub goals: Vec<Goal>,
}

/// Parse a goal set, rejecting the shapes that would make a result meaningless.
///
/// The validation is deliberately narrow. It does not check that `expect` names nodes that
/// exist (a run names each that does not, in [`GoalReport::expect_missing`]) but it does refuse a goal with an
/// empty `expect`, because recall against an empty set is either 0/0 or 1 depending on which
/// arm you ask, and a benchmark that silently scores it is publishing an artifact.
///
/// A negative goal is the one shape allowed an empty `expect`, and it has to say so: it names
/// the absence it expects in `expect_absent`, and that name is checked against the query
/// engine's list here, so a misspelled code fails at parse rather than as a goal that can
/// never pass.
pub fn parse_goals(text: &str) -> Result<GoalSet> {
    let set: GoalSet = yidam_core::yaml::from_str(text)?;
    crate::tiers::warn_keys(crate::tiers::Kind::Goals, text);
    hold(set)
}

/// [`parse_goals`] with no word about an experimental key, for a command that edits the set and
/// scores nothing.
pub(crate) fn read_goals(text: &str) -> Result<GoalSet> {
    hold(yidam_core::yaml::from_str(text)?)
}

/// `set`, held to the rules [`parse_goals`] states.
fn hold(set: GoalSet) -> Result<GoalSet> {
    if set.version != GOALS_VERSION {
        bail!(
            "goal set declares version {} and this build reads {GOALS_VERSION} — refusing \
             rather than scoring a file it may be mis-reading",
            set.version
        );
    }
    if set.goals.is_empty() {
        bail!("the goal set declares no goals");
    }
    let mut seen = std::collections::BTreeSet::new();
    for goal in &set.goals {
        match (&goal.expect_absent, goal.expect.is_empty()) {
            (None, false) => {}
            (None, true) => bail!(
                "goal `{}` has an empty `expect` — recall against an empty answer set is \
                 not a number. A question whose answer is that the corpus has nothing is a \
                 negative goal: give it `expect_absent: <code>` instead",
                goal.id
            ),
            (Some(_), false) => bail!(
                "goal `{}` declares both `expect` and `expect_absent` — a goal either has an \
                 answer set or expects none, and scoring it both ways would report two \
                 results for one question",
                goal.id
            ),
            (Some(code), true) => {
                let codes = crate::cmd::query::absence::CODES;
                if !codes.contains(&code.as_str()) {
                    bail!(
                        "goal `{}` expects the absence `{code}`, which the query engine never \
                         reports. Its codes are: {}",
                        goal.id,
                        codes.join(", ")
                    );
                }
                if goal.anchored.is_none() {
                    bail!(
                        "goal `{}` declares `expect_absent` and no anchored query — the code \
                         is the query engine's, so without the anchored arm nothing can \
                         report it",
                        goal.id
                    );
                }
            }
        }
        if !seen.insert(goal.id.clone()) {
            bail!(
                "goal id `{}` appears twice; ids identify a row in the report",
                goal.id
            );
        }
        if goal.anchored.is_none() && goal.anchored_omitted_because.is_none() {
            bail!(
                "goal `{}` has no anchored query and no `anchored_omitted_because` — an arm \
                 omitted without a stated reason reads as an arm that lost",
                goal.id
            );
        }
        if goal.flat.is_none() && goal.flat_omitted_because.is_none() {
            bail!(
                "goal `{}` has no flat query and no `flat_omitted_because` — an arm omitted \
                 without a stated reason reads as an arm that lost",
                goal.id
            );
        }
        if goal
            .added_after
            .as_deref()
            .is_some_and(|s| s.trim().is_empty())
        {
            bail!(
                "goal `{}` declares `added_after` with nothing in it — the field exists to \
                 name what the goal was written for, and an empty one marks the goal \
                 post-hoc while withholding the only fact that lets a reader weigh it",
                goal.id
            );
        }
    }
    Ok(set)
}

// ── identity ──────────────────────────────────────────────────────────────────

/// The corpus-relative id of a node, from whatever path an arm reported.
///
/// Both retrieval bodies emit `path`, and both emit it repo-relative
/// (`.yidam/corpus/<class>/<name>.yml`) — the vector rows because `embed` strips the root
/// before writing the record, the keyword body because it formats the same shape. Anything
/// that is *not* under the corpus — a catalog entry, a dependency's node — has no corpus id
/// and keeps its path, so it is visibly foreign in the report and scores as a miss. That is
/// correct rather than unfortunate: the flat arm searches a wider set than the corpus, and
/// hiding the difference would flatter it.
pub fn node_id(path: &str) -> String {
    let path = crate::paths::slash_str(path);
    let under_corpus = match path.split_once(".yidam/corpus/") {
        Some((_, rest)) => rest,
        None => &path,
    };
    crate::corpus::NodePath::under_corpus(under_corpus).into_string()
}

/// An `expect` entry as [`node_id`] writes a node, `class/name.yml`, read from what was
/// written by hand by [`crate::corpus::NodeId::typed`] under the corpus directory `corpus_dir`.
pub(crate) fn expected_id(raw: &str, corpus_dir: &str) -> String {
    format!("{}.yml", crate::corpus::NodeId::typed(raw, corpus_dir))
}

// ── the report ────────────────────────────────────────────────────────────────

/// What the corpus can show, independent of what the arms did.
///
/// Carried on every report because #264's decision 3 requires it: *"Every report prints N,
/// class count, and `N/min|C|` beside the measured ratio, so a reader can see when the
/// corpus is the binding constraint."*
#[derive(Debug, serde::Serialize)]
pub struct CorpusShape {
    pub nodes: usize,
    pub classes: usize,
    pub smallest_class: String,
    pub smallest_class_size: usize,
    /// `N / min|C|` — the most a class predicate alone could ever narrow this corpus.
    pub narrowing_ceiling: f64,
    /// Whether that ceiling reaches the low end of the range the paper claims.
    pub ceiling_reaches_claim: bool,
}

#[derive(Debug, serde::Serialize)]
pub struct ArmReport {
    pub arm: &'static str,
    pub ran: bool,
    /// Why this arm did not run: the goal set's stated reason, or the tooling's.
    pub unavailable_reason: Option<String>,
    /// Node ids the arm put in front of the agent, in rank order.
    ///
    /// Capped by [`RETURNED_SHOWN`] — the full-scan arm's candidate set is the corpus, and a
    /// four-thousand-entry array in a report is not a result, it is a copy of the input.
    /// `candidates` is the number that matters and is never capped.
    pub returned: Vec<String>,
    pub hits: Vec<String>,
    /// How many nodes the agent had to consider. **Precision's denominator**, and not
    /// `returned.len()`: the full-scan arm considers every node and returns the ones that
    /// answer, so scoring it on what it returned would give it perfect precision for
    /// reading the whole corpus.
    pub candidates: Option<usize>,
    pub precision: Option<f64>,
    pub recall: Option<f64>,
    /// Nodes an agent consuming this answer would have to read — the same number as
    /// `candidates`, named for what it costs rather than for what it scores.
    pub nodes_read: Option<usize>,
    /// `chars / 4` over those nodes' instance text, the approximation `export_llms`
    /// documents. The arms are charged the same per-node rate, so they differ only in
    /// *which* nodes and *how many* — which is the whole comparison.
    pub tokens: Option<usize>,
    /// Nodes the *engine* touched to produce the answer, where that differs from what the
    /// agent read. `None` for the two arms where it does not.
    ///
    /// The anchored arm is the only one with an inside. `flat` and `full-scan` hand the agent
    /// exactly the nodes they considered, so one number says everything; a typed walk
    /// evaluates predicates and tests hop classes on nodes the agent never sees. Charging the
    /// agent for those would be wrong — it issues one query and receives rows — and *omitting
    /// them entirely* would let the arm look free, which is the more flattering error and
    /// therefore the one worth a field.
    pub traversal_nodes_read: Option<usize>,
    /// The absence code the arm's engine gave for an empty answer, when it gave one.
    ///
    /// The two engines keep separate lists: the anchored arm's is the query engine's, the flat
    /// arm's is `retrieve`'s. Left out of the JSON when there is none, as the two fields below
    /// are, because `--scaling` serializes this struct into a committed baseline and has no
    /// absence to report.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub absence: Option<String>,
    /// How the arm did on a negative goal. `None` on every other goal, and on an arm that did
    /// not run or that has no verdict to give (full-scan reads everything by definition).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub negative: Option<Verdict>,
    /// Why the verdict is `not-applicable`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub negative_reason: Option<&'static str>,
}

/// An arm's result on a negative goal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    /// The arm said the corpus has nothing — and, for the anchored arm, said why in the code
    /// the goal names.
    Pass,
    /// The arm returned nodes, or the anchored arm gave a different reason for returning none.
    Fail,
    /// The arm cannot say "nothing" on this route, so returning nodes is not a wrong answer.
    NotApplicable,
}

/// Why the flat arm has no verdict on the index route.
///
/// No score threshold is applied to turn a weak match into an absence: `retrieve` has none,
/// for the reason `serve/absence.rs` gives, and a threshold chosen here would be this
/// command's answer and not the server's.
const FLAT_ALWAYS_ANSWERS: &str = "nearest-neighbour retrieval returns the k closest nodes \
     for any question, so it has no way to answer that there are none";

/// How many ranked ids a report shows per arm before it is summarising rather than listing.
const RETURNED_SHOWN: usize = 20;

impl ArmReport {
    /// An arm with nothing filled in, for a caller that computes its own aggregate.
    ///
    /// `--scaling`'s full-scan arm reads every node for every goal, so its cost is one
    /// number for the whole size rather than one per goal, and going through [`Self::scored`]
    /// would mean materialising four thousand ids to count them.
    pub(crate) fn empty(arm: &'static str) -> Self {
        Self {
            arm,
            ran: false,
            unavailable_reason: None,
            returned: Vec::new(),
            hits: Vec::new(),
            candidates: None,
            precision: None,
            recall: None,
            nodes_read: None,
            tokens: None,
            traversal_nodes_read: None,
            absence: None,
            negative: None,
            negative_reason: None,
        }
    }

    pub(crate) fn unavailable(arm: &'static str, reason: impl Into<String>) -> Self {
        Self {
            arm,
            ran: false,
            unavailable_reason: Some(reason.into()),
            returned: Vec::new(),
            hits: Vec::new(),
            candidates: None,
            precision: None,
            recall: None,
            nodes_read: None,
            tokens: None,
            traversal_nodes_read: None,
            absence: None,
            negative: None,
            negative_reason: None,
        }
    }

    /// Score a candidate set against the goal's exhaustive expected set.
    ///
    /// Precision over an empty candidate set is `None`, not 0. An arm that considered
    /// nothing has no precision — 0/0 is undefined, and recording it as zero would drag a
    /// mean downward on a goal where the arm made no claim at all.
    fn scored(
        arm: &'static str,
        candidates: Vec<String>,
        expect: &[String],
        chars: &BTreeMap<String, usize>,
    ) -> Self {
        let hits: Vec<String> = candidates
            .iter()
            .filter(|id| expect.contains(id))
            .cloned()
            .collect();
        let considered = candidates.len();
        let precision = match considered {
            0 => None,
            n => Some(hits.len() as f64 / n as f64),
        };
        let recall = match expect.is_empty() {
            true => None,
            false => Some(hits.len() as f64 / expect.len() as f64),
        };
        let read: usize = candidates
            .iter()
            .map(|id| chars.get(id).copied().unwrap_or_default())
            .sum();
        let mut returned = candidates;
        returned.truncate(RETURNED_SHOWN);
        Self {
            arm,
            ran: true,
            unavailable_reason: None,
            candidates: Some(considered),
            nodes_read: Some(considered),
            tokens: Some(read / 4),
            returned,
            hits,
            precision,
            recall,
            traversal_nodes_read: None,
            absence: None,
            negative: None,
            negative_reason: None,
        }
    }

    /// Record the absence code the engine gave, if it gave one.
    fn absent(mut self, code: Option<String>) -> Self {
        self.absence = code;
        self
    }

    /// Drop the scores a negative goal cannot have.
    ///
    /// With no answer set, precision would be 0 over whatever was returned and recall 0/0.
    /// Neither is a measurement; the cost fields are, and they stay.
    fn unscored(mut self) -> Self {
        self.precision = None;
        self.recall = None;
        self
    }

    /// The anchored arm's verdict on a negative goal: nothing returned, for the reason named.
    ///
    /// An arm that did not run keeps no verdict. A rejected query is a defect in the goal set,
    /// which is what `unavailable_reason` already says.
    fn judged_anchored(mut self, expected: &str) -> Self {
        if !self.ran {
            return self;
        }
        let said_so = self.candidates == Some(0) && self.absence.as_deref() == Some(expected);
        self.negative = Some(match said_so {
            true => Verdict::Pass,
            false => Verdict::Fail,
        });
        self.unscored()
    }

    /// The flat arm's verdict on a negative goal.
    ///
    /// Its absence code is `retrieve`'s own and is reported, not compared with the goal's: the
    /// two engines keep different lists, and the question for this arm is only whether it
    /// handed the agent nodes for a question that has no answer.
    fn judged_flat(mut self, retrieval: RetrievalArm) -> Self {
        if !self.ran {
            return self;
        }
        self.negative = Some(match (self.candidates, retrieval) {
            (Some(0), _) => Verdict::Pass,
            (_, RetrievalArm::Keyword) => Verdict::Fail,
            (_, RetrievalArm::Index) => {
                self.negative_reason = Some(FLAT_ALWAYS_ANSWERS);
                Verdict::NotApplicable
            }
        });
        self.unscored()
    }

    /// Record what the engine touched inside, for an arm that has an inside.
    fn walked(mut self, nodes: usize) -> Self {
        self.traversal_nodes_read = Some(nodes);
        self
    }
}

#[derive(Debug, serde::Serialize)]
pub struct GoalReport {
    pub id: String,
    pub question: String,
    pub kind: String,
    /// Path length the goal set declares, `None` where no path expresses the goal.
    pub hops: Option<usize>,
    /// The goal set's own argument for including this goal.
    ///
    /// Carried into the report rather than left in the source file, because #264's standard
    /// is that the benchmark be *arguable*: a reader handed a number should not have to open
    /// another file to find out why the goal is in the set.
    pub why: String,
    pub expect: Vec<String>,
    /// Those of `expect` the corpus does not have (#2718). No arm can return one, so each lowers
    /// every arm's recall, and the score says nothing about the arm.
    pub expect_missing: Vec<String>,
    /// The absence a negative goal expects, `None` on a goal with an answer set.
    pub expect_absent: Option<String>,
    pub counts_toward_ratio: bool,
    /// The goal set's own admission that this goal was not pre-registered, carried through
    /// for the same reason `why` is: the report must not be able to disagree with the file.
    pub added_after: Option<String>,
    pub flat: ArmReport,
    pub full_scan: ArmReport,
    pub anchored: ArmReport,
}

#[derive(Debug, serde::Serialize)]
pub struct Summary {
    /// Goals both arms could express, and which therefore carry the comparison.
    pub compared: usize,
    /// Goals one arm could not express. Negative goals are not among them: they are counted
    /// in `negative`.
    pub reported_only: usize,
    /// Goals carrying `added_after`. Counted rather than excluded: a post-hoc goal is
    /// comparable, unlike an unanchorable one, so dropping it from the mean would hide a
    /// real measurement. What it needs is to be visible, not gone.
    pub added_after: usize,
    pub flat_mean_precision: Option<f64>,
    pub flat_mean_recall: Option<f64>,
    pub full_scan_mean_precision: Option<f64>,
    pub full_scan_mean_recall: Option<f64>,
    pub anchored_mean_precision: Option<f64>,
    pub anchored_mean_recall: Option<f64>,
    /// The negative goals, counted apart from the means. `None` when the goal set has none.
    pub negative: Option<NegativeSummary>,
}

/// How the arms did on the goals whose answer is that the corpus has nothing.
///
/// Counts and not a rate. A goal set carries a handful of these, and "50%" of two goals reads
/// as a measurement where "1 of 2" reads as what it is.
#[derive(Debug, PartialEq, Eq, serde::Serialize)]
pub struct NegativeSummary {
    pub goals: usize,
    pub anchored_passed: usize,
    pub flat_passed: usize,
    /// Goals where the flat arm had no verdict — every one of them on the index route.
    pub flat_not_applicable: usize,
}

/// Which retrieval answered every arm that resolves text.
///
/// One field for the run rather than one per arm, because one state answers them all: the flat
/// arm's `retrieve` and the anchored arm's entry read the same [`ServerState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum RetrievalArm {
    /// The index `retrieve` reads: fused with keyword search when it is local (#1672), the
    /// vector ranking alone when it is remote. The only arm a run without `--keyword` accepts.
    Index,
    /// Keyword search alone, forced by `--keyword`.
    Keyword,
}

#[derive(Debug, serde::Serialize)]
pub struct BenchReport {
    /// The goal set's own name for the corpus it was written against.
    pub goal_set: String,
    /// Which retrieval was measured. `keyword` only under `--keyword`, and never comparable
    /// with an `index` run's numbers.
    pub retrieval: RetrievalArm,
    /// `regression-guard` — what a single-corpus run is worth. Never `evidence`.
    pub standing: &'static str,
    pub standing_reason: String,
    pub budget: usize,
    pub corpus: CorpusShape,
    pub goals: Vec<GoalReport>,
    pub summary: Summary,
}

// ── running ───────────────────────────────────────────────────────────────────

/// The flat arm: `retrieve`, exactly as `serve --mcp` dispatches it.
///
/// Routed through `tools::call` by tool name rather than through the retrieval function, so
/// that this is provably the same path an agent takes — envelope, error convention and all.
/// The envelope carries the payload as pretty-printed JSON in `content[0].text`.
fn flat_arm(
    // `&mut` only because `tools::call` is, since RFC-0029's write tier put a reload behind
    // one dispatch arm. Nothing here writes: `retrieve` is a core read tool, and this arm
    // exists precisely to run it down the same path an agent takes.
    state: &mut ServerState,
    query: &str,
    budget: usize,
    expect: &[String],
    chars: &BTreeMap<String, usize>,
) -> ArmReport {
    let args = serde_json::json!({ "query": query, "k": budget });
    let envelope = tools::call(state, "retrieve", &args);
    if envelope["isError"].as_bool().unwrap_or(false) {
        let message = envelope["content"][0]["text"]
            .as_str()
            .unwrap_or("retrieve failed")
            .to_string();
        return ArmReport::unavailable("flat", message);
    }
    let payload: serde_json::Value = envelope["content"][0]["text"]
        .as_str()
        .and_then(|t| serde_json::from_str(t).ok())
        .unwrap_or_default();
    let returned = payload["results"]
        .as_array()
        .map(|rows| {
            rows.iter()
                .filter_map(|r| r["path"].as_str())
                .map(node_id)
                .collect()
        })
        .unwrap_or_default();
    let absence = payload["absence"]["code"].as_str().map(str::to_string);
    ArmReport::scored("flat", returned, expect, chars).absent(absence)
}

/// The anchored arm: enter by similarity, traverse by typed edge (#263).
///
/// **This is the arm the whole benchmark exists to score.** `docs/research/system` argues
/// that ontological anchoring converts an O(*n*) scan into an O(depth) walk; the flat and
/// full-scan arms are the two things it is claimed to beat, and until #261 and #263 there was
/// no third arm to compare them against — `bench` reported it unavailable on every goal, which
/// is honest and is not a measurement.
///
/// Routed through [`crate::cmd::query::run_on`] with the server's own `Retrieval`, for the
/// reason `flat_arm` goes through `tools::call`: this must provably be the path an agent
/// takes, not a reimplementation of it that could quietly differ in the arm's favour.
///
/// `limit` is the budget, so the arm is scored on what it put in front of the agent under the
/// same cap the flat arm gets — precision at fixed budget, which is #264's stated baseline.
/// `anchor_k` stays at the default 1: widening the entry and then walking from every entry is
/// a flood wearing a type, and an arm allowed to widen until it hits the answer is measuring
/// the person who tuned it.
fn anchored_arm(
    graph: &crate::cmd::query::Graph,
    retrieval: &crate::retrieval::Retrieval,
    installed: &[crate::deps::ResolvedDependency],
    query: &str,
    budget: usize,
    expect: &[String],
    chars: &BTreeMap<String, usize>,
) -> ArmReport {
    let opts = crate::cmd::query::Options {
        limit: budget,
        ..Default::default()
    };
    let ctx = crate::cmd::query::Context::served(graph, Some(retrieval), installed.to_vec());
    let report = crate::cmd::query::run_on(&ctx, query, &opts);
    if let Some(rejection) = report.rejected {
        // A rejected query is a defect in the goal set, not a result, and it must never be
        // scored as a miss: an arm that answers nothing because the query was malformed would
        // drag the mean down and read as the mechanism failing.
        return ArmReport::unavailable(
            "anchored",
            format!(
                "the goal's query was rejected ({}): {}",
                rejection.code, rejection.message
            ),
        );
    }
    let returned: Vec<String> = report
        .results
        .iter()
        .filter_map(|row| row.get("node").and_then(|v| v.as_str()))
        .map(node_id)
        .collect();
    let absence = report.absence.as_ref().map(|a| a.code.to_string());
    ArmReport::scored("anchored", returned, expect, chars)
        .walked(report.cost.nodes_read)
        .absent(absence)
}

/// The full-scan arm: read the whole corpus and find the answer inside it.
///
/// This is the long-context regime, and **it is the only arm the paper's O(*n*) claim is
/// actually about**. `outline.md` §5 says candidates evaluated is "≈ k (top-k retrieval) *or*
/// document count (full scan)" and then that blind cost grows without bound as N grows. Only
/// the second half of that disjunction does. Against top-*k*, blind cost is `k ×
/// tokens-per-candidate` — constant in N — so a benchmark that offered only the flat arm
/// would be reporting the `k` we chose.
///
/// Its recall is 1 by construction: everything is read, so nothing is missed. That is not a
/// win, it is the definition of the baseline — the arm pays for it in `candidates`, which is
/// N, and in `tokens`, which is the whole corpus. Precision is `|expect| / N`, which is the
/// quantity that decays as the corpus grows.
fn full_scan_arm(ids: &[String], expect: &[String], chars: &BTreeMap<String, usize>) -> ArmReport {
    ArmReport::scored("full-scan", ids.to_vec(), expect, chars)
}

/// Every local node's id, in corpus order, and the size of its instance text.
///
/// One pass, because both arms are charged the same per-node rate: they differ in which
/// nodes and how many, and nothing else. Charging them differently is how a benchmark
/// arrives at the answer it wanted.
fn corpus_text(state: &ServerState) -> (Vec<String>, BTreeMap<String, usize>) {
    let mut ids = Vec::new();
    let mut chars = BTreeMap::new();
    for node in state.nodes.iter().filter(|n| n.is_local()) {
        let id = format!("{}.yml", node.id);
        chars.insert(id.clone(), node.content.len());
        ids.push(id);
    }
    (ids, chars)
}

/// What the corpus is, measured rather than declared.
fn corpus_shape(state: &ServerState) -> CorpusShape {
    let mut sizes: BTreeMap<&str, usize> = BTreeMap::new();
    for node in state.nodes.iter().filter(|n| n.is_local()) {
        *sizes.entry(node.class.as_str()).or_default() += 1;
    }
    let nodes = sizes.values().sum();
    let smallest = sizes.iter().min_by_key(|(name, size)| (**size, **name));
    let (smallest_class, smallest_class_size) = match smallest {
        Some((name, size)) => (name.to_string(), *size),
        None => (String::new(), 0),
    };
    let narrowing_ceiling = match smallest_class_size {
        0 => 0.0,
        size => nodes as f64 / size as f64,
    };
    CorpusShape {
        nodes,
        classes: sizes.len(),
        smallest_class,
        smallest_class_size,
        narrowing_ceiling,
        ceiling_reaches_claim: narrowing_ceiling >= CLAIMED_NARROWING_FLOOR,
    }
}

/// Why a run over this corpus is a regression guard, said in the report rather than only in
/// the goal set's header — the two must not be able to disagree.
fn standing_reason(shape: &CorpusShape, retrieval: RetrievalArm) -> String {
    let lead = match retrieval {
        RetrievalArm::Index => String::new(),
        RetrievalArm::Keyword => format!("{KEYWORD_MEASURED} "),
    };
    let base = lead
        + "a single-corpus run is a regression guard, not evidence: it catches the \
           traversal path getting more expensive between commits and cannot separate the \
           arms on cost. Evidence comes from `bench --scaling` over generated corpora.";
    match shape.ceiling_reaches_claim {
        true => base,
        false => format!(
            "{base} This corpus additionally cannot show the claimed effect at all: its \
             class-narrowing ceiling is {:.1}x ({} nodes / {} in `{}`, the smallest class), \
             against a claimed {CLAIMED_NARROWING_FLOOR:.0}-100x. That is unreachable \
             arithmetic, not an unmet target.",
            shape.narrowing_ceiling, shape.nodes, shape.smallest_class_size, shape.smallest_class
        ),
    }
}

/// What a `--keyword` report says before anything else.
const KEYWORD_MEASURED: &str = "Retrieval was forced to keyword search by `--keyword`, so \
     every arm that resolves text ran on BM25 whether or not an index exists. These numbers \
     measure keyword search, not the index, and are not comparable with a run without the \
     flag.";

fn mean(values: &[f64]) -> Option<f64> {
    match values.is_empty() {
        true => None,
        false => Some(values.iter().sum::<f64>() / values.len() as f64),
    }
}

fn summarize(goals: &[GoalReport]) -> Summary {
    let compared: Vec<&GoalReport> = goals.iter().filter(|g| g.counts_toward_ratio).collect();
    let collect = |pick: fn(&GoalReport) -> &ArmReport, field: fn(&ArmReport) -> Option<f64>| {
        compared
            .iter()
            .filter_map(|g| field(pick(g)))
            .collect::<Vec<f64>>()
    };
    let negative: Vec<&GoalReport> = goals.iter().filter(|g| g.expect_absent.is_some()).collect();
    let verdicts = |pick: fn(&GoalReport) -> &ArmReport, verdict: Verdict| {
        negative
            .iter()
            .filter(|g| pick(g).negative == Some(verdict))
            .count()
    };
    Summary {
        negative: match negative.is_empty() {
            true => None,
            false => Some(NegativeSummary {
                goals: negative.len(),
                anchored_passed: verdicts(|g| &g.anchored, Verdict::Pass),
                flat_passed: verdicts(|g| &g.flat, Verdict::Pass),
                flat_not_applicable: verdicts(|g| &g.flat, Verdict::NotApplicable),
            }),
        },
        compared: compared.len(),
        reported_only: goals.len() - compared.len() - negative.len(),
        added_after: goals.iter().filter(|g| g.added_after.is_some()).count(),
        flat_mean_precision: mean(&collect(|g| &g.flat, |a| a.precision)),
        flat_mean_recall: mean(&collect(|g| &g.flat, |a| a.recall)),
        full_scan_mean_precision: mean(&collect(|g| &g.full_scan, |a| a.precision)),
        full_scan_mean_recall: mean(&collect(|g| &g.full_scan, |a| a.recall)),
        anchored_mean_precision: mean(&collect(|g| &g.anchored, |a| a.precision)),
        anchored_mean_recall: mean(&collect(|g| &g.anchored, |a| a.recall)),
    }
}

/// Score the goal set over this corpus.
///
/// `keyword` forces keyword search for every arm. Without it a degraded corpus is refused, as
/// the module doc argues.
pub fn run(root: &std::path::Path, budget: usize, keyword: bool) -> Result<BenchReport> {
    let goals_path = yidam_bench_dir(root).join(GOALS_FILE);
    if !goals_path.is_file() {
        bail!(
            "no goal set at {} — `bench` does not invent one, because a benchmark that \
             supplies its own goals measures whoever wrote the fallback",
            goals_path.display()
        );
    }
    let set = parse_goals(&std::fs::read_to_string(&goals_path)?)?;

    let mut state = ServerState::load(root)?;
    // A benchmark is not an agent. The load opens the record when the corpus declares one, and
    // the flat arm dispatches through `tools::call`, the one write site — so left in place a run
    // would append a `retrieve` line per flat goal and no `query` line for the anchored arm,
    // counting as usage and showing the two arms unevenly.
    state.record = None;
    let retrieval = match keyword {
        // Replaces whatever was loaded, so an indexed corpus answers exactly as one with no
        // index does, and no model is ever asked to load.
        true => {
            state.retrieval = crate::retrieval::Retrieval::NoIndex;
            RetrievalArm::Keyword
        }
        false => {
            if let Some(reason) = state.retrieval.degraded_reason() {
                bail!(
                    "the flat arm would be keyword search ({reason}), and beating keyword \
                     search proves nothing about retrieval. Build the index and run a binary \
                     that can read it: `yidam embed && yidam index build`, with `--features \
                     vector-read`. To measure keyword search itself, pass `--keyword`."
                );
            }
            RetrievalArm::Index
        }
    };

    let shape = corpus_shape(&state);
    let (all_ids, chars) = corpus_text(&state);
    // The corpus as the query engine reads it, loaded once for every goal — the same
    // structure `serve --mcp` holds, and for the same reason.
    let graph = crate::cmd::query::Graph::load(root);
    // The server's dependency set, read once at its load above, as `serve` hands a query.
    let installed = state.installed();
    let goals = set
        .goals
        .iter()
        .map(|goal| {
            let expect: Vec<String> = goal
                .expect
                .iter()
                .map(|e| expected_id(e, &graph.corpus_dir))
                .collect();
            let flat = match &goal.flat {
                Some(query) => flat_arm(&mut state, query, budget, &expect, &chars),
                None => ArmReport::unavailable(
                    "flat",
                    goal.flat_omitted_because.clone().unwrap_or_default(),
                ),
            };
            let anchored = match &goal.anchored {
                Some(query) => anchored_arm(
                    &graph,
                    &state.retrieval,
                    &installed,
                    query,
                    budget,
                    &expect,
                    &chars,
                ),
                None => ArmReport::unavailable(
                    "anchored",
                    goal.anchored_omitted_because.clone().unwrap_or_default(),
                ),
            };
            // The full-scan arm has no query to omit: reading everything is available for
            // every goal, which is exactly why it is the baseline the claim is measured
            // against rather than a competitor.
            let full_scan = full_scan_arm(&all_ids, &expect, &chars);
            // A negative goal has no answer set to score against, so each arm is judged on
            // whether it said the corpus has nothing. Full-scan gets no verdict: it reads
            // everything whatever the question, and stays in the row for what that costs.
            let (flat, anchored, full_scan) = match goal.expect_absent.as_deref() {
                Some(code) => (
                    flat.judged_flat(retrieval),
                    anchored.judged_anchored(code),
                    full_scan.unscored(),
                ),
                None => (flat, anchored, full_scan),
            };
            GoalReport {
                id: goal.id.clone(),
                question: goal.question.clone(),
                kind: goal.kind.clone(),
                hops: goal.hops,
                why: goal.why.clone(),
                counts_toward_ratio: goal.counts_toward_ratio(),
                added_after: goal.added_after.clone(),
                expect_absent: goal.expect_absent.clone(),
                expect_missing: expect
                    .iter()
                    .filter(|e| !all_ids.contains(e))
                    .cloned()
                    .collect(),
                expect,
                flat,
                full_scan,
                anchored,
            }
        })
        .collect::<Vec<_>>();

    let summary = summarize(&goals);
    Ok(BenchReport {
        goal_set: set.corpus.clone(),
        retrieval,
        standing: "regression-guard",
        standing_reason: standing_reason(&shape, retrieval),
        budget,
        corpus: shape,
        goals,
        summary,
    })
}

// ── rendering ─────────────────────────────────────────────────────────────────

fn pct(value: Option<f64>) -> String {
    match value {
        Some(v) => format!("{:.0}%", v * 100.0),
        None => "—".to_string(),
    }
}

/// A goal set's stated reason, on one line.
///
/// The reasons are authored as YAML folded scalars and arrive with their newlines intact.
/// They are prose worth reading in full, so this reflows rather than truncating — it only
/// stops a reason from breaking the two-lines-per-goal shape the rest of the report has.
pub(crate) fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// One arm's line. `negative_goal` is the row's kind, which an arm without a verdict cannot
/// tell from its own fields.
fn render_arm(arm: &ArmReport, negative_goal: bool) -> String {
    if !arm.ran {
        let reason = arm.unavailable_reason.as_deref().map(one_line);
        return format!(
            "    {:<10} not run — {}\n",
            arm.arm,
            match reason.as_deref() {
                Some("") | None => "no reason given",
                Some(text) => text,
            }
        );
    }
    let walked = match arm.traversal_nodes_read {
        Some(walked) => format!("  (walk touched {walked})"),
        None => String::new(),
    };
    if let Some(verdict) = arm.negative {
        // What the arm said, then what that is worth. A negative goal has no precision to
        // print, and "precision —" on a row that passed would read as a missing number.
        let said = match (&arm.absence, arm.candidates.unwrap_or(0)) {
            (Some(code), 0) => format!("absent {code}"),
            (_, n) => format!("returned {n} node(s)"),
        };
        let verdict = match (verdict, arm.negative_reason) {
            (Verdict::Pass, _) => "pass".to_string(),
            (Verdict::Fail, _) => "fail".to_string(),
            (Verdict::NotApplicable, reason) => {
                format!("not applicable: {}", reason.unwrap_or("no reason given"))
            }
        };
        return format!(
            "    {:<10} {said} — {verdict}; read {} node(s) / {} token(s){walked}\n",
            arm.arm,
            arm.nodes_read.unwrap_or(0),
            arm.tokens.unwrap_or(0),
        );
    }
    if negative_goal {
        // Full-scan. Printing "precision —  recall —  0 correct" here would read as a miss
        // on a goal where returning nothing is the correct answer.
        return format!(
            "    {:<10} no verdict, it reads the corpus whatever is asked; read {} node(s) / \
             {} token(s)\n",
            arm.arm,
            arm.nodes_read.unwrap_or(0),
            arm.tokens.unwrap_or(0),
        );
    }
    format!(
        "    {:<10} precision {}  recall {}  read {} node(s) / {} token(s), {} correct{}\n",
        arm.arm,
        pct(arm.precision),
        pct(arm.recall),
        arm.nodes_read.unwrap_or(0),
        arm.tokens.unwrap_or(0),
        arm.hits.len(),
        // Printed rather than left to the JSON. An arm whose engine touched most of the
        // corpus to hand back two nodes has not converted a scan into a walk, and that is
        // exactly the failure a two-node result set makes invisible.
        walked
    )
}

pub fn render(report: &BenchReport) -> String {
    let c = &report.corpus;
    // First, and on its own line, so a pasted head of the output still carries it.
    let mut out = match report.retrieval {
        RetrievalArm::Index => String::new(),
        RetrievalArm::Keyword => "retrieval: keyword search (--keyword), not the index\n".into(),
    };
    let _ = write!(
        out,
        "{} node(s) across {} class(es) — class-narrowing ceiling {:.1}x \
         (smallest class `{}`, {} node(s))\nbudget k={}\n\n{}\n\n",
        c.nodes,
        c.classes,
        c.narrowing_ceiling,
        c.smallest_class,
        c.smallest_class_size,
        report.budget,
        report.standing_reason,
    );
    for goal in &report.goals {
        let _ = writeln!(
            out,
            "  {}{}{}",
            goal.id,
            match (&goal.expect_absent, goal.counts_toward_ratio) {
                (Some(code), _) => format!("  (negative: expects {code})"),
                (None, true) => String::new(),
                (None, false) => "  (reported, not compared)".to_string(),
            },
            // Marked rather than dropped. A post-hoc goal is not incomparable the way an
            // unanchorable one is — it is comparable and differently sourced — so its
            // numbers stay in the mean and the row says where it came from.
            match &goal.added_after {
                Some(source) => format!("  (added after {})", one_line(source)),
                None => String::new(),
            }
        );
        if !goal.expect_missing.is_empty() {
            let _ = writeln!(
                out,
                "    expects {}, which this corpus does not have — correct the goal; until then \
                 no arm can score full recall",
                goal.expect_missing.join(", ")
            );
        }
        let negative = goal.expect_absent.is_some();
        out.push_str(&render_arm(&goal.flat, negative));
        out.push_str(&render_arm(&goal.full_scan, negative));
        out.push_str(&render_arm(&goal.anchored, negative));
    }
    let s = &report.summary;
    let _ = write!(out,
        "\n{} goal(s) compared{}, {} reported only{}\n  flat       mean precision {}  mean recall {}\n  full-scan  mean precision {}  mean recall {}\n  anchored   mean precision {}  mean recall {}\n",
        s.compared,
        match report.retrieval {
            RetrievalArm::Index => "",
            RetrievalArm::Keyword => " over keyword search",
        },
        s.reported_only,
        // Absent from the line when no goal carries it, so a pre-registered goal set reads
        // exactly as it did before the field existed — the shape every committed goal set
        // written before it has.
        match s.added_after {
            0 => String::new(),
            n => format!(", {n} added after the fact"),
        },
        pct(s.flat_mean_precision),
        pct(s.flat_mean_recall),
        pct(s.full_scan_mean_precision),
        pct(s.full_scan_mean_recall),
        pct(s.anchored_mean_precision),
        pct(s.anchored_mean_recall),
    );
    // Its own line, and only when the goal set has one: these goals are in none of the means
    // above, and a goal set without them reads exactly as it did before the kind existed.
    if let Some(n) = &s.negative {
        let _ = writeln!(
            out,
            "{} negative goal(s): anchored passed {}, flat passed {}{}",
            n.goals,
            n.anchored_passed,
            n.flat_passed,
            match n.flat_not_applicable {
                0 => String::new(),
                k => format!(" ({k} not applicable)"),
            },
        );
    }
    out.trim_end().to_string()
}

/// Measure the goal set against every arm.
/// `yidam bench --scaling --write`: generated corpora as repositories under `dir`.
pub(crate) fn write(
    dir: &std::path::Path,
    corpus: &str,
    keyword: bool,
    format: crate::report::Format,
) -> Result<()> {
    if keyword {
        bail!("`--keyword` chooses how an arm retrieves, and `--write` runs no arm");
    }
    let report = on_disk::run(dir, corpus)?;
    if format.is_json() {
        return crate::report::emit(&crate::paths::working_root()?, report);
    }
    println!("{}", on_disk::render(&report));
    Ok(())
}

pub fn bench(
    root: Option<&std::path::Path>,
    budget: usize,
    scaling: bool,
    keyword: bool,
    format: crate::report::Format,
) -> Result<()> {
    // Refused rather than ignored: `--scaling` has no retrieval arm to force, and its numbers
    // are the one baseline `bench` has, which a keyword run must not be read against.
    if scaling && keyword {
        bail!(
            "`--keyword` and `--scaling` measure different things: `--scaling` has no \
             retrieval arm, and its numbers are the baseline `bench_baseline.rs` holds. Run \
             them separately."
        );
    }
    if scaling {
        let report = scaling::run()?;
        if format.is_json() {
            return crate::report::emit(&crate::paths::working_root()?, report);
        }
        println!("{}", scaling::render(&report));
        return Ok(());
    }
    let root = crate::paths::resolve_root(root)?;
    let report = run(&root, budget, keyword)?;
    crate::report::finish(&root, format, report, |r| println!("{}", render(r)))
}

#[cfg(test)]
mod tests {
    /// A goal set's own reason, standing in for one in these fixtures. The distinction it
    /// pins is the load-bearing one: an arm that *cannot express* a goal is absent from the
    /// mean, where an arm that ran and answered nothing scores zero and drags it.
    const GOAL_CANNOT_EXPRESS: &str =
        "the ontology has no vocabulary for this distinction, so no path of typed hops \
         separates the answer";

    use super::*;

    const MINIMAL: &str = r#"
version: 1
corpus: test
goals:
  - id: one
    question: q
    kind: traversal
    hops: 1
    anchored: 'reach -measured-by-> gage'
    flat: which gage
    expect:
      - gage/canyon-outlet.yml
"#;

    #[test]
    fn a_goal_set_parses_and_both_arms_count() {
        let set = parse_goals(MINIMAL).unwrap();
        assert_eq!(set.version, 1);
        assert_eq!(set.goals.len(), 1);
        assert!(set.goals[0].counts_toward_ratio());
    }

    /// Recall against an empty answer set is 0/0 for one arm and 1 for another depending on
    /// how you squint. A benchmark that scores it is publishing an artifact.
    #[test]
    fn a_goal_with_no_expected_answer_is_refused() {
        let text = MINIMAL.replace("      - gage/canyon-outlet.yml\n", "");
        let err = parse_goals(&text).unwrap_err().to_string();
        assert!(err.contains("empty `expect`"), "{err}");
        // The refusal names the way to ask the question it refused.
        assert!(err.contains("expect_absent"), "{err}");
    }

    #[test]
    fn a_duplicate_goal_id_is_refused() {
        let doubled = format!("{MINIMAL}{}", MINIMAL.split_once("goals:\n").unwrap().1);
        let err = parse_goals(&doubled).unwrap_err().to_string();
        assert!(err.contains("appears twice"), "{err}");
    }

    /// An arm dropped without a stated reason is indistinguishable in the report from an arm
    /// that ran and lost, which is the direction the whole file is arranged against.
    #[test]
    fn an_omitted_arm_must_say_why() {
        let text = MINIMAL.replace("    flat: which gage\n", "");
        let err = parse_goals(&text).unwrap_err().to_string();
        assert!(err.contains("flat_omitted_because"), "{err}");

        let text = MINIMAL.replace("    anchored: 'reach -measured-by-> gage'\n", "");
        let err = parse_goals(&text).unwrap_err().to_string();
        assert!(err.contains("anchored_omitted_because"), "{err}");
    }

    #[test]
    fn a_goal_only_one_arm_can_express_is_reported_and_not_compared() {
        let text = MINIMAL.replace(
            "    flat: which gage\n",
            "    flat: null\n    flat_omitted_because: retrieval cannot filter on standing\n",
        );
        let set = parse_goals(&text).unwrap();
        assert!(!set.goals[0].counts_toward_ratio());
    }

    /// Every goal committed before the field existed, and every goal written under rule 1
    /// after it, says nothing — so absence has to mean pre-registered and cost nothing.
    #[test]
    fn a_goal_that_says_nothing_about_its_provenance_is_pre_registered() {
        let set = parse_goals(MINIMAL).unwrap();
        assert_eq!(set.goals[0].added_after, None);
    }

    /// A post-hoc goal is comparable — it is differently *sourced*, not differently
    /// expressible — so marking it must not take it out of the mean the way `flat: null`
    /// does.
    #[test]
    fn a_goal_added_after_the_fact_still_counts_toward_the_ratio() {
        let text = MINIMAL.replace(
            "    flat: which gage\n",
            "    flat: which gage\n    added_after: '#717'\n",
        );
        let set = parse_goals(&text).unwrap();
        assert_eq!(set.goals[0].added_after.as_deref(), Some("#717"));
        assert!(set.goals[0].counts_toward_ratio());
    }

    /// The same rule the omitted arms are held to: the mark without the source names a goal
    /// as post-hoc and withholds the one fact that would let a reader weigh it.
    #[test]
    fn a_goal_marked_post_hoc_must_say_what_it_was_added_for() {
        let text = MINIMAL.replace(
            "    flat: which gage\n",
            "    flat: which gage\n    added_after: ''\n",
        );
        let err = parse_goals(&text).unwrap_err().to_string();
        assert!(err.contains("`added_after` with nothing in it"), "{err}");
    }

    // ── identity ──────────────────────────────────────────────────────────────

    #[test]
    fn both_retrieval_bodies_report_paths_this_reduces_to_a_node_id() {
        assert_eq!(
            node_id(".yidam/corpus/gage/canyon-outlet.yml"),
            "gage/canyon-outlet.yml"
        );
        assert_eq!(
            node_id(".yidam\\corpus\\gage\\canyon-outlet.yml"),
            "gage/canyon-outlet.yml"
        );
    }

    /// The form `bench` writes, pinned for every shape a retrieval body's `path` takes
    /// (#1637): the text after the first `.yidam/corpus/` wherever it sits, `.yml` kept, a
    /// backslash slashed first, and the whole path kept when the directory does not occur.
    #[test]
    fn node_id_writes_what_follows_the_first_corpus_directory() {
        for (path, written) in [
            (
                ".yidam/corpus/gage/canyon-outlet.yml",
                "gage/canyon-outlet.yml",
            ),
            (".yidam/corpus/a/b/x.yml", "a/b/x.yml"),
            (".yidam/corpus/gage.ont.yml", "gage.ont.yml"),
            (".yidam/corpus/a/x", "a/x"),
            (r".yidam\corpus\a\b\x.yml", "a/b/x.yml"),
            ("/r/.yidam/corpus/gage/x.yml", "gage/x.yml"),
            ("../r/.yidam/corpus/gage/x.yml", "gage/x.yml"),
            (
                ".yidam/corpus/a/.yidam/corpus/b.yml",
                "a/.yidam/corpus/b.yml",
            ),
        ] {
            assert_eq!(node_id(path), written, "{path}");
        }
    }

    #[test]
    fn node_id_keeps_the_whole_path_of_anything_outside_the_corpus() {
        for (path, written) in [
            (".yidam/catalog/usgs-nwis.md", ".yidam/catalog/usgs-nwis.md"),
            (
                ".yidam/tonpa/other/corpus/gage/canyon-outlet.yml",
                ".yidam/tonpa/other/corpus/gage/canyon-outlet.yml",
            ),
            ("gage/x.yml", "gage/x.yml"),
            (".yidam/corpusx/gage/x.yml", ".yidam/corpusx/gage/x.yml"),
            (r".yidam\catalog\c.md", ".yidam/catalog/c.md"),
        ] {
            assert_eq!(node_id(path), written, "{path}");
        }
    }

    /// A catalog entry and a dependency's node are both indexed and both retrievable.
    /// Neither is a node of this corpus, so neither may quietly acquire an id that could
    /// match an `expect` entry — they score as misses, which is what they are.
    #[test]
    fn a_result_outside_the_corpus_keeps_its_path_and_cannot_match() {
        assert_eq!(
            node_id(".yidam/catalog/usgs-nwis.md"),
            ".yidam/catalog/usgs-nwis.md"
        );
        let dep = node_id(".yidam/tonpa/other/corpus/gage/canyon-outlet.yml");
        assert_ne!(dep, "gage/canyon-outlet.yml");
    }

    #[test]
    fn an_expect_entry_is_read_however_it_was_written() {
        for written in [
            "gage/canyon-outlet.yml",
            "gage/canyon-outlet",
            "/gage/canyon-outlet.yml",
            ".yidam/corpus/gage/canyon-outlet.yml",
            "  gage/canyon-outlet.yml  ",
        ] {
            assert_eq!(
                expected_id(written, ".yidam/corpus"),
                "gage/canyon-outlet.yml",
                "{written}"
            );
        }
    }

    /// A node id typed by hand, through each of the four readers of one: `neighbors`,
    /// `query --paths`, a goal's `expect` and a citation's `node:` (#1956). Each spelling gets
    /// the same answer from all four, which is the node at that path under the corpus, or none.
    ///
    /// Before #1956 each reader had its own rule: `./a/x` missed in three and was found in one,
    /// and `a/x.yml.yml` reached `a/x.yml` in two and `a/x.yml.yml` in the other two.
    #[test]
    fn every_reader_of_a_typed_node_id_gives_the_same_answer() {
        let dir = tempfile::tempdir().unwrap();
        let corpus = dir.path().join(".yidam/corpus");
        std::fs::create_dir_all(corpus.join("a")).unwrap();
        std::fs::write(corpus.join("a.ont.yml"), "class: a\nlabel: A\n").unwrap();
        for (file, label) in [
            ("x.yml", "X"),
            ("y.yml", "Y"),
            ("z.yml", "Z"),
            ("x.yml.yml", "X twice"),
        ] {
            let text = format!("class: a\nlabel: {label}\n");
            std::fs::write(corpus.join("a").join(file), text).unwrap();
        }
        let report = crate::cmd::graph::graph_data(&crate::corpus::Corpus::open(dir.path()));
        let graph = crate::cmd::query::Graph::load(dir.path());
        let paths: Vec<String> = graph.nodes.iter().map(|n| node_id(&n.rel)).collect();
        let keys = crate::citation::local::corpus(&graph.nodes);

        let neighbors = |s: &str| crate::cmd::graph::find_node(&report, s).map(|n| n.node.clone());
        let query_paths = |s: &str| {
            crate::cmd::query::paths::resolve(&graph, s)
                .map(|i| crate::cmd::query::exec::id_of(&graph.nodes[i], &graph.corpus_dir))
        };
        let expect =
            |s: &str| Some(expected_id(s, &graph.corpus_dir)).filter(|e| paths.contains(e));
        let citation = |s: &str| {
            let key = crate::citation::local::key_of(s);
            keys.contains_key(&key).then(|| format!("{key}.yml"))
        };

        let first = Some("a/x.yml");
        let second = Some("a/x.yml.yml");
        for (written, names) in [
            ("a/x", first),
            ("a/x.yml", first),
            ("  a/x  ", first),
            ("\ta/x.yml\n", first),
            ("/a/x", first),
            ("/a/x.yml", first),
            ("//a/x", first),
            (".yidam/corpus/a/x.yml", first),
            (".yidam/corpus/a/x", first),
            ("/.yidam/corpus/a/x.yml", first),
            ("./a/x", first),
            ("./a/x.yml", first),
            ("./.yidam/corpus/a/x.yml", first),
            ("/./a/x", first),
            (".//a/x", first),
            ("././a/x", first),
            ("a/x.yml.yml", second),
            ("./a/x.yml.yml", second),
            ("/.yidam/corpus/a/x.yml.yml", second),
            ("a/x.yml.yml.yml", None),
            ("a/nosuch", None),
            ("x", None),
            ("a/x/", None),
            (".yidam/corpusx/a/x", None),
            ("", None),
        ] {
            let answers = [
                ("neighbors", neighbors(written)),
                ("query --paths", query_paths(written)),
                ("bench expect", expect(written)),
                ("citation node:", citation(written)),
            ];
            for (reader, answer) in answers {
                assert_eq!(answer.as_deref(), names, "{reader} read {written:?}");
            }
        }
    }

    // ── scoring ───────────────────────────────────────────────────────────────

    /// Four nodes of 40 characters each, so token arithmetic in these tests is checkable by
    /// hand: 40 chars is 10 tokens under the `chars / 4` approximation.
    fn chars_fixture() -> BTreeMap<String, usize> {
        ["a/one.yml", "a/two.yml", "b/three.yml", "b/four.yml"]
            .into_iter()
            .map(|id| (id.to_string(), 40usize))
            .collect()
    }

    #[test]
    fn precision_and_recall_are_computed_against_the_exhaustive_expected_set() {
        let expect = vec!["a/one.yml".to_string(), "a/two.yml".to_string()];
        let arm = ArmReport::scored(
            "flat",
            vec![
                "a/one.yml".to_string(),
                "b/three.yml".to_string(),
                "b/four.yml".to_string(),
            ],
            &expect,
            &chars_fixture(),
        );
        assert_eq!(arm.hits, vec!["a/one.yml"]);
        assert_eq!(arm.precision, Some(1.0 / 3.0));
        assert_eq!(arm.recall, Some(0.5));
        assert_eq!(arm.nodes_read, Some(3));
        assert_eq!(arm.candidates, Some(3));
        // Three nodes of 40 characters, charged at the one rate both arms pay.
        assert_eq!(arm.tokens, Some(30));
    }

    /// The full-scan arm's recall is 1 by construction — it reads everything, so it misses
    /// nothing. That is the definition of the baseline, not a win, and it pays for it in
    /// candidates and tokens. Precision is `|expect| / N`, the quantity that decays as the
    /// corpus grows, and the reason O(*n*) lives on this arm and not on top-*k*.
    #[test]
    fn the_full_scan_arm_has_perfect_recall_and_pays_the_whole_corpus_for_it() {
        let chars = chars_fixture();
        let all: Vec<String> = chars.keys().cloned().collect();
        let expect = vec!["a/one.yml".to_string()];
        let arm = full_scan_arm(&all, &expect, &chars);
        assert_eq!(arm.recall, Some(1.0));
        assert_eq!(arm.precision, Some(0.25));
        assert_eq!(arm.candidates, Some(4));
        assert_eq!(arm.tokens, Some(40));
    }

    /// Precision's denominator is the candidate set, not what came back. Scoring the
    /// full-scan arm on what it "returned" would hand it perfect precision for reading the
    /// entire corpus, which is the exact inversion of what it costs.
    #[test]
    fn precision_is_scored_on_candidates_rather_than_on_the_listed_result() {
        let chars: BTreeMap<String, usize> =
            (0..50).map(|i| (format!("a/n{i}.yml"), 4usize)).collect();
        let all: Vec<String> = chars.keys().cloned().collect();
        let expect = vec!["a/n0.yml".to_string()];
        let arm = full_scan_arm(&all, &expect, &chars);
        assert_eq!(arm.candidates, Some(50));
        assert_eq!(arm.precision, Some(1.0 / 50.0));
        assert_eq!(
            arm.returned.len(),
            RETURNED_SHOWN,
            "the listing is capped; the score is not"
        );
    }

    /// 0/0 is undefined, and recording it as zero drags the mean down on a goal where the
    /// arm made no claim at all.
    #[test]
    fn an_arm_that_returned_nothing_has_no_precision_rather_than_zero() {
        let expect = vec!["a/one.yml".to_string()];
        let arm = ArmReport::scored("flat", vec![], &expect, &chars_fixture());
        assert_eq!(arm.precision, None);
        assert_eq!(arm.recall, Some(0.0));
    }

    // ── corpus shape ──────────────────────────────────────────────────────────

    /// The numbers #264's decision 3 requires beside every ratio, on the corpus that
    /// prompted the requirement: 8 nodes, 3 classes, smallest class 2, ceiling 4x against a
    /// claimed 10-100x.
    #[test]
    fn the_streamflow_ceiling_is_reported_as_unreachable() {
        let shape = CorpusShape {
            nodes: 8,
            classes: 3,
            smallest_class: "gage".to_string(),
            smallest_class_size: 2,
            narrowing_ceiling: 4.0,
            ceiling_reaches_claim: false,
        };
        let reason = standing_reason(&shape, RetrievalArm::Index);
        assert!(reason.contains("regression guard"), "{reason}");
        assert!(reason.contains("4.0x"), "{reason}");
        assert!(reason.contains("unreachable arithmetic"), "{reason}");
    }

    /// A corpus that *can* show the effect still only gets a regression guard from a
    /// single-corpus run — the ceiling and the standing are two different facts.
    #[test]
    fn clearing_the_ceiling_does_not_promote_a_single_corpus_run_to_evidence() {
        let shape = CorpusShape {
            nodes: 102,
            classes: 12,
            smallest_class: "boundary-case".to_string(),
            smallest_class_size: 1,
            narrowing_ceiling: 102.0,
            ceiling_reaches_claim: true,
        };
        let reason = standing_reason(&shape, RetrievalArm::Index);
        assert!(reason.contains("regression guard"), "{reason}");
        assert!(!reason.contains("unreachable"), "{reason}");
    }

    // ── summary ───────────────────────────────────────────────────────────────

    fn goal_report(id: &str, counts: bool, flat_precision: Option<f64>) -> GoalReport {
        GoalReport {
            id: id.to_string(),
            question: String::new(),
            kind: "traversal".to_string(),
            hops: Some(1),
            why: String::new(),
            expect: vec!["a/one.yml".to_string()],
            counts_toward_ratio: counts,
            added_after: None,
            expect_missing: vec![],
            expect_absent: None,
            flat: ArmReport {
                arm: "flat",
                ran: flat_precision.is_some(),
                unavailable_reason: None,
                returned: vec![],
                hits: vec![],
                candidates: Some(0),
                precision: flat_precision,
                recall: flat_precision,
                nodes_read: Some(0),
                tokens: Some(0),
                traversal_nodes_read: None,
                absence: None,
                negative: None,
                negative_reason: None,
            },
            full_scan: ArmReport::scored(
                "full-scan",
                vec!["a/one.yml".to_string()],
                &["a/one.yml".to_string()],
                &chars_fixture(),
            ),
            anchored: ArmReport::unavailable("anchored", GOAL_CANNOT_EXPRESS),
        }
    }

    /// The rule the goal set states and this has to enforce: a goal only one arm can
    /// express is reported and kept out of the mean.
    #[test]
    fn the_mean_excludes_goals_only_one_arm_can_express() {
        let goals = vec![
            goal_report("compared", true, Some(1.0)),
            goal_report("uncomparable", false, Some(0.0)),
        ];
        let summary = summarize(&goals);
        assert_eq!(summary.compared, 1);
        assert_eq!(summary.reported_only, 1);
        assert_eq!(summary.flat_mean_precision, Some(1.0));
    }

    #[test]
    fn an_arm_that_cannot_express_a_goal_reports_its_absence_rather_than_scoring_zero() {
        let goals = vec![goal_report("one", true, Some(1.0))];
        let summary = summarize(&goals);
        assert_eq!(summary.anchored_mean_precision, None);
        assert!(!goals[0].anchored.ran);
        assert_eq!(
            goals[0].anchored.unavailable_reason.as_deref(),
            Some(GOAL_CANNOT_EXPRESS)
        );
    }

    /// The shape every render test needs, summarized from the goals rather than asserted
    /// alongside them, so a test cannot claim a count the goals do not support.
    fn bench_report(goals: Vec<GoalReport>) -> BenchReport {
        let shape = CorpusShape {
            nodes: 8,
            classes: 3,
            smallest_class: "gage".to_string(),
            smallest_class_size: 2,
            narrowing_ceiling: 4.0,
            ceiling_reaches_claim: false,
        };
        BenchReport {
            goal_set: "test".to_string(),
            retrieval: RetrievalArm::Index,
            standing: "regression-guard",
            standing_reason: standing_reason(&shape, RetrievalArm::Index),
            budget: 5,
            summary: summarize(&goals),
            corpus: shape,
            goals,
        }
    }

    #[test]
    fn the_text_report_states_the_standing_and_the_ceiling() {
        let report = bench_report(vec![goal_report("one", true, Some(1.0))]);
        let text = render(&report);
        assert!(text.contains("ceiling 4.0x"), "{text}");
        assert!(text.contains("regression guard"), "{text}");
        assert!(text.contains("budget k=5"), "{text}");
        assert!(text.contains("not run"), "{text}");
    }

    /// A keyword number must not be readable as the index's, in either format.
    #[test]
    fn a_keyword_run_says_so_first_and_in_the_summary() {
        let mut report = bench_report(vec![goal_report("one", true, Some(1.0))]);
        report.retrieval = RetrievalArm::Keyword;
        report.standing_reason = standing_reason(&report.corpus, RetrievalArm::Keyword);
        let text = render(&report);
        assert!(
            text.starts_with("retrieval: keyword search (--keyword), not the index\n"),
            "{text}"
        );
        assert!(text.contains("compared over keyword search,"), "{text}");
        assert!(text.contains("not comparable with a run without"), "{text}");
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["retrieval"], "keyword");
    }

    /// The default run reads as it did before `--keyword` existed.
    #[test]
    fn an_index_run_carries_no_keyword_wording() {
        let report = bench_report(vec![goal_report("one", true, Some(1.0))]);
        let text = render(&report);
        assert!(!text.contains("keyword"), "{text}");
        let json = serde_json::to_value(&report).unwrap();
        assert_eq!(json["retrieval"], "index");
    }

    // ── provenance ────────────────────────────────────────────────────────────

    /// The field costs a pre-registered goal set nothing. Every goal set committed before it
    /// existed carries no `added_after:`, and its report has to read exactly as it did —
    /// otherwise the field taxes the honest case to label the dishonest one.
    #[test]
    fn a_pre_registered_goal_set_renders_as_it_did_before_the_field_existed() {
        let text = render(&bench_report(vec![
            goal_report("one", true, Some(1.0)),
            goal_report("two", false, Some(0.0)),
        ]));
        assert!(!text.contains("added after"), "{text}");
        assert!(
            text.contains("\n1 goal(s) compared, 1 reported only\n"),
            "{text}"
        );
    }

    /// The gap #854 names: the goal set said in a comment that one goal was written after
    /// the results, and the report printed it in the same column as the six that were not.
    /// A reader of the output could not tell them apart; only a reader of the file could.
    #[test]
    fn a_goal_added_after_the_fact_is_marked_in_the_table_and_counted_in_the_summary() {
        let mut post_hoc = goal_report("two", true, Some(1.0));
        post_hoc.added_after = Some("#717".to_string());
        let report = bench_report(vec![goal_report("one", true, Some(1.0)), post_hoc]);
        assert_eq!(report.summary.added_after, 1);

        let text = render(&report);
        assert!(text.contains("two  (added after #717)"), "{text}");
        // The row that was pre-registered stays unmarked, or the mark distinguishes nothing.
        assert!(text.contains("\n  one\n"), "{text}");
        assert!(
            text.contains("\n2 goal(s) compared, 0 reported only, 1 added after the fact\n"),
            "{text}"
        );
    }

    /// Provenance and comparability are two facts, and a goal can carry both. The marks are
    /// printed side by side rather than one shadowing the other.
    #[test]
    fn a_goal_can_be_both_reported_only_and_added_after_the_fact() {
        let mut goal = goal_report("both", false, Some(0.0));
        goal.added_after = Some("#717".to_string());
        let text = render(&bench_report(vec![goal]));
        assert!(
            text.contains("both  (reported, not compared)  (added after #717)"),
            "{text}"
        );
    }

    // ── negative goals (#1907) ────────────────────────────────────────────────

    /// `MINIMAL` with its answer set replaced by an expected absence.
    fn negative_goal_set(code: &str) -> String {
        MINIMAL.replace(
            "    expect:\n      - gage/canyon-outlet.yml\n",
            &format!("    expect_absent: {code}\n"),
        )
    }

    #[test]
    fn a_negative_goal_parses_and_stays_out_of_the_ratio() {
        let set = parse_goals(&negative_goal_set("relationship-unauthored")).unwrap();
        let goal = &set.goals[0];
        assert_eq!(
            goal.expect_absent.as_deref(),
            Some("relationship-unauthored")
        );
        assert!(goal.expect.is_empty());
        // Both arms are present, and it still does not count: it has no answer set.
        assert!(!goal.counts_toward_ratio());
    }

    /// A goal has an answer set or expects none. One carrying both would be scored twice.
    #[test]
    fn a_goal_with_both_an_answer_set_and_an_expected_absence_is_refused() {
        let text = MINIMAL.replace(
            "    expect:\n",
            "    expect_absent: no-match\n    expect:\n",
        );
        let err = parse_goals(&text).unwrap_err().to_string();
        assert!(err.contains("both `expect` and `expect_absent`"), "{err}");
    }

    /// A misspelled code is a goal that can never pass, and it would fail as the arm's fault.
    /// `no-term-match` is the sharper case: it is a real code, but `retrieve`'s, not the
    /// query engine's.
    #[test]
    fn an_expected_absence_the_query_engine_never_reports_is_refused() {
        for code in ["relationship-unauthord", "no-term-match", ""] {
            let err = parse_goals(&negative_goal_set(&format!("'{code}'")))
                .unwrap_err()
                .to_string();
            assert!(err.contains("never reports"), "{code}: {err}");
            assert!(err.contains("relationship-unauthored"), "{code}: {err}");
        }
    }

    #[test]
    fn a_negative_goal_without_an_anchored_query_is_refused() {
        let text = negative_goal_set("no-match").replace(
            "    anchored: 'reach -measured-by-> gage'\n",
            "    anchored: null\n    anchored_omitted_because: no path expresses it\n",
        );
        let err = parse_goals(&text).unwrap_err().to_string();
        assert!(err.contains("no anchored query"), "{err}");
    }

    fn arm(arm: &'static str, returned: &[&str], absence: Option<&str>) -> ArmReport {
        let returned = returned.iter().map(|s| s.to_string()).collect();
        ArmReport::scored(arm, returned, &[], &chars_fixture()).absent(absence.map(str::to_string))
    }

    #[test]
    fn the_anchored_arm_passes_only_on_the_absence_the_goal_names() {
        let pass = arm("anchored", &[], Some("relationship-unauthored"))
            .judged_anchored("relationship-unauthored");
        assert_eq!(pass.negative, Some(Verdict::Pass));
        // No answer set, so no score: a pass must not arrive carrying "precision 0%".
        assert_eq!((pass.precision, pass.recall), (None, None));

        // Nothing returned, for another reason. This is the case naming the code exists for.
        let other = arm("anchored", &[], Some("relationship-unknown"))
            .judged_anchored("relationship-unauthored");
        assert_eq!(other.negative, Some(Verdict::Fail));

        let rows = arm("anchored", &["a/one.yml"], None).judged_anchored("no-match");
        assert_eq!(rows.negative, Some(Verdict::Fail));
        assert_eq!(rows.precision, None);
        // The cost of the wrong answer is still a measurement.
        assert_eq!(rows.nodes_read, Some(1));
    }

    /// A rejected query is a defect in the goal set. It is not a failed negative goal.
    #[test]
    fn an_arm_that_did_not_run_has_no_verdict() {
        let anchored = ArmReport::unavailable("anchored", "rejected").judged_anchored("no-match");
        assert_eq!(anchored.negative, None);
        let flat = ArmReport::unavailable("flat", "failed").judged_flat(RetrievalArm::Keyword);
        assert_eq!(flat.negative, None);
    }

    #[test]
    fn the_flat_arm_has_no_verdict_on_the_index_route_and_fails_on_keyword() {
        let nothing = arm("flat", &[], Some("no-term-match")).judged_flat(RetrievalArm::Keyword);
        assert_eq!(nothing.negative, Some(Verdict::Pass));
        // `retrieve`'s code is reported and never compared with the goal's.
        assert_eq!(nothing.absence.as_deref(), Some("no-term-match"));

        let keyword = arm("flat", &["a/one.yml"], None).judged_flat(RetrievalArm::Keyword);
        assert_eq!(keyword.negative, Some(Verdict::Fail));
        assert_eq!(keyword.negative_reason, None);

        let index = arm("flat", &["a/one.yml"], None).judged_flat(RetrievalArm::Index);
        assert_eq!(index.negative, Some(Verdict::NotApplicable));
        assert_eq!(index.negative_reason, Some(FLAT_ALWAYS_ANSWERS));

        // The index route can still say nothing, when a filter admits no rows.
        let empty = arm("flat", &[], Some("class-unpopulated")).judged_flat(RetrievalArm::Index);
        assert_eq!(empty.negative, Some(Verdict::Pass));
    }

    fn negative_report(id: &str, flat: ArmReport, anchored: ArmReport) -> GoalReport {
        GoalReport {
            expect: Vec::new(),
            expect_absent: Some("relationship-unauthored".to_string()),
            flat,
            anchored,
            full_scan: arm("full-scan", &["a/one.yml", "a/two.yml"], None).unscored(),
            ..goal_report(id, false, None)
        }
    }

    fn negative_fixture() -> Vec<GoalReport> {
        vec![
            goal_report("compared", true, Some(1.0)),
            goal_report("uncomparable", false, Some(0.0)),
            negative_report(
                "held",
                arm("flat", &["a/one.yml"], None).judged_flat(RetrievalArm::Index),
                arm("anchored", &[], Some("relationship-unauthored"))
                    .walked(3)
                    .judged_anchored("relationship-unauthored"),
            ),
            negative_report(
                "missed",
                arm("flat", &[], Some("no-term-match")).judged_flat(RetrievalArm::Index),
                arm("anchored", &["a/two.yml"], None).judged_anchored("relationship-unauthored"),
            ),
        ]
    }

    /// The means are over goals with an answer set. A negative goal moves none of them, and
    /// is not counted as "reported only" either: that count is the goals an arm could not
    /// express.
    #[test]
    fn negative_goals_are_counted_apart_from_the_means() {
        let with = summarize(&negative_fixture());
        let without = summarize(&negative_fixture()[..2]);
        assert_eq!((with.compared, with.reported_only), (1, 1));
        assert_eq!(with.flat_mean_precision, without.flat_mean_precision);
        assert_eq!(
            with.full_scan_mean_precision,
            without.full_scan_mean_precision
        );
        assert_eq!(
            with.negative,
            Some(NegativeSummary {
                goals: 2,
                anchored_passed: 1,
                flat_passed: 1,
                flat_not_applicable: 1,
            })
        );
        assert_eq!(without.negative, None);
    }

    #[test]
    fn a_negative_goal_renders_what_each_arm_said_and_a_line_of_its_own() {
        let text = render(&bench_report(negative_fixture()));
        assert!(
            text.contains("\n  held  (negative: expects relationship-unauthored)\n"),
            "{text}"
        );
        assert!(
            text.contains(
                "    anchored   absent relationship-unauthored — pass; read 0 node(s) / 0 \
                 token(s)  (walk touched 3)\n"
            ),
            "{text}"
        );
        assert!(
            text.contains("    flat       returned 1 node(s) — not applicable: nearest-neighbour"),
            "{text}"
        );
        assert!(
            text.contains("    anchored   returned 1 node(s) — fail; read 1 node(s)"),
            "{text}"
        );
        assert!(
            text.contains("    flat       absent no-term-match — pass;"),
            "{text}"
        );
        assert!(
            text.contains(
                "    full-scan  no verdict, it reads the corpus whatever is asked; read 2 node(s)"
            ),
            "{text}"
        );
        assert!(!text.contains("recall —  read 2 node(s)"), "{text}");
        assert!(
            text.contains("\n1 goal(s) compared, 1 reported only\n"),
            "{text}"
        );
        assert!(
            text.ends_with(
                "\n2 negative goal(s): anchored passed 1, flat passed 1 (1 not applicable)"
            ),
            "{text}"
        );
    }

    /// The kind costs a goal set without it nothing, in either format: no line, no key on an
    /// arm, and `--scaling`'s committed baseline serializes the same struct.
    #[test]
    fn a_goal_set_with_no_negative_goal_reports_as_it_did_before_the_kind_existed() {
        let report = bench_report(negative_fixture().into_iter().take(2).collect());
        let text = render(&report);
        assert!(!text.contains("negative"), "{text}");
        assert!(text.ends_with("mean recall —"), "{text}");
        let json = serde_json::to_value(&report).unwrap();
        for arm in ["flat", "full_scan", "anchored"] {
            let keys = json["goals"][0][arm].as_object().unwrap();
            for key in ["absence", "negative", "negative_reason"] {
                assert!(!keys.contains_key(key), "{arm} carries {key}");
            }
        }
        assert!(json["summary"]["negative"].is_null());
    }

    #[test]
    fn a_verdict_serializes_as_the_word_the_report_prints() {
        let goals = negative_fixture();
        let json = serde_json::to_value(&goals[2]).unwrap();
        assert_eq!(json["expect_absent"], "relationship-unauthored");
        assert_eq!(json["anchored"]["negative"], "pass");
        assert_eq!(json["anchored"]["absence"], "relationship-unauthored");
        assert_eq!(json["flat"]["negative"], "not-applicable");
        assert!(json["full_scan"].get("negative").is_none());
        assert!(json["full_scan"]["precision"].is_null());
    }
}

/// The keys of the two files here, for the public roster: see `src/file_keys.rs`.
#[cfg(test)]
pub(crate) mod keys {
    use super::questions::{parse_questions, Question, QuestionSet};
    use super::*;
    use crate::file_keys::{names_of, File};
    use crate::tiers::Kind;

    const QUESTIONS: &str = r#"
version: 1
corpus: ohio
questions:
  - id: q1
    question: How many?
    kind: numeric
    cites: [gage/a]
    also:
      - [gage/b]
    value: ["3"]
    standing: open
    why: It is asked.
    added_after: "1"
"#;

    const GOALS: &str = r#"
version: 1
corpus: ohio
goals:
  - id: g1
    question: Which?
    kind: traversal
    hops: 1
    anchored: gage
    anchored_omitted_because: x
    flat: gage
    flat_omitted_because: x
    expect: [gage/a]
    expect_absent: x
    why: It is asked.
    added_after: "1"
"#;

    /// Each sets every key, which no one question or goal may, so both are refused after the
    /// parse and after the warning.
    pub(crate) fn files() -> [File; 2] {
        [
            File::yaml::<QuestionSet>(Kind::Questions, ".yidam/bench/questions.yml", QUESTIONS)
                .unlisted("", &names_of::<QuestionSet>())
                .unlisted("questions[]", &names_of::<Question>())
                .reader("parse_questions", |text| drop(parse_questions(text))),
            File::yaml::<GoalSet>(Kind::Goals, ".yidam/bench/goals.yml", GOALS)
                .unlisted("", &names_of::<GoalSet>())
                .unlisted("goals[]", &names_of::<Goal>())
                .reader("parse_goals", |text| drop(parse_goals(text))),
        ]
    }
}
