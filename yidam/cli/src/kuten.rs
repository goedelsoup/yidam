//! The kuten a corpus holds — RFC-0028, and the reporting half specified in §9.
//!
//! A kuten is a committed, vendored declaration of what a corpus's practice is aimed at. It
//! narrows and parameterizes the loop; it may not widen the model. This module is the model
//! behind `yidam kuten check`: read the **vendored** declaration, measure the repository's
//! own history, and say where the two disagree.
//!
//! # Nothing here decides anything
//!
//! Divergence from a kuten is a question for a person, never a defect. `due`'s argument
//! applies verbatim — *a corpus with three expired sources is not unhealthy, it is owed* — so
//! the comparison produces findings and no verdict, and the command exits zero.
//!
//! # The vintage rule is the whole of A0's lesson
//!
//! A0 measured eighteen derived corpora and reported a second cluster that was not there.
//! Two controls dissolved it, and the first is that **a repository works from the prelude it
//! vendored**. Three candidates had vendored a prelude with no `phase` verb and no closed
//! vocabulary; their zero phase usage and their 43%/73% "violations" were properties of the
//! template they hold. So [`Vintage`] is read from the *vendored* `GRAPH.md`, and a metric
//! that vendored prelude could not have produced is reported as [`Verdict::Vintage`] and
//! never as divergence.
//!
//! # Why the comparison takes data and not a repository
//!
//! [`compare`] is a pure function of a profile, a measurement and a vintage. That is what
//! lets the six repositories which defined the `inquiry` cluster be encoded as their measured
//! shapes and asserted against — the proof obligation #574 sets — without those corpora being
//! in this checkout. [`measure`] is the thin part that reads a working tree.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use anyhow::Context as _;
use serde::{Deserialize, Serialize};

pub(crate) mod block;
/// The `AGENTS.md` declaration block, re-exported from `block.rs` where it is written.
///
/// A populated slot has exactly two places it can reach a reader — this block and
/// [`compare`] — and the guard that holds every populated slot to a consumer has to be able
/// to ask both. That guard is a test outside the crate, so the block is public as `compare` is.
pub use block::render_block;

/// Where a vendored kuten lives, relative to the repository root.
pub const VENDORED_DIR: &str = ".yidam/.vendor/prelude/kuten";

/// The decision record naming which kuten this corpus adopted, and at what revision.
pub const DECISION_PATH: &str = ".yidam/decisions/kuten.yml";

/// A closed band a measured value is read against.
///
/// Both ends are inclusive. A0's cluster is stated as ranges over six repositories, and a
/// repository sitting exactly on an end is one of the six.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq)]
pub struct Band {
    pub low: f64,
    pub high: f64,
}

impl Band {
    pub fn holds(&self, value: f64) -> bool {
        // A tolerance, because the bands are quoted to two decimal places and a ratio is
        // not. Without it a repository measured at 0.4999 fails a band whose author wrote
        // 0.50 meaning "a half".
        const EPSILON: f64 = 1e-9;
        value >= self.low - EPSILON && value <= self.high + EPSILON
    }

    pub fn describe(&self) -> String {
        format!("{:.2}–{:.2}", self.low, self.high)
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct Phases {
    pub types: Vec<String>,
    pub commit_share: Band,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Vocabulary {
    pub verbs: Vec<String>,
    pub off_vocabulary_share: Band,
}

// The `classes` slot is not here, and its absence is #692's finding. It declared bands on
// nodes-per-commit and median node length, and both measured a repository's **age**: nothing
// read them at matched maturity, `compare` takes no age term, and the fit spanned an 18x age
// range — rho(authored, nodes_per_commit) = -0.886 over the six members. A band on a quantity
// monotone in age is a window every member passes through and then exits, including all six
// that defined it.
//
// The quantities are still measured and still reported: [`Measurement::nodes_per_commit`] and
// [`Measurement::median_node_lines`] are in every report. What is retired is judging them
// against a range. The profile's comment where the slot used to be carries the argument, and
// RFC-0028's "A0's `classes` bands, retired" carries it beside the correction it supersedes.

/// The direction of the arrow between corpus and object — RFC-0028 §6.
///
/// `authored` is the default and the only value `inquiry` proposes: the corpus is written in
/// git, `GRAPH.md`'s premise holds, and every history-derived surface applies. `projected`
/// says the arrow runs object → corpus — the corpus is regenerated from the object by the
/// repository's own tooling, and `git log` is the audit trail of the project rather than of
/// the corpus. Projection is a **declared state**, not misuse: the largest repository in A0's
/// population reached it deliberately (#582), and a model with no word for it forces every
/// repository that reaches the same conclusion to re-derive it.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Direction {
    #[default]
    Authored,
    Projected,
}

impl Direction {
    pub fn name(self) -> &'static str {
        match self {
            Self::Authored => "authored",
            Self::Projected => "projected",
        }
    }

    /// The state in the words a reader of `doctor` or `AGENTS.md` needs.
    pub fn describe(self) -> &'static str {
        match self {
            Self::Authored => "the corpus is authored in git",
            Self::Projected => "the corpus is projected from its object",
        }
    }
}

/// The artifact outside the corpus, and the direction of the arrow between them.
///
/// # There is no `paths` field, and that is settled
///
/// RFC-0028 §4 describes the slot as naming the object's paths. It cannot, and the reason is
/// structural rather than a matter of taste. A kuten is an **upstream-authored profile**
/// vendored unchanged: `inquiry` is one profile serving six repositories with six different
/// object shapes, and [`Declaration`] — the only thing a corpus writes — is `{kuten,
/// revision}`. There is no channel by which a corpus supplies paths to it. Paths are a fact
/// about a repository, not about a practice.
///
/// So the live register lives in `[object] paths` in `.yidam/config.toml`, on the precedent
/// RFC-0028 §9 already argues for the clocks: **the kuten proposes values, never holds live
/// ones.** What the kuten declares here is the one thing that *is* a property of the
/// practice — which way the arrow runs.
#[derive(Debug, Clone, Deserialize)]
pub struct Object {
    #[serde(default)]
    pub direction: Direction,
}

/// Which of a repository's two registers a path belongs to — RFC-0028 §4.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Register {
    /// The corpus. Everything the declared vocabulary governs, and the default: a path no
    /// declaration claims is corpus, because a repository that has said nothing about an
    /// object has exactly one register.
    Corpus,
    /// The artifact outside the corpus, as `[object] paths` names it.
    Object,
}

/// Which registers one commit's paths fall in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Touch {
    CorpusOnly,
    ObjectOnly,
    Both,
    /// The commit lists no paths at all.
    ///
    /// **Governed by the corpus register, and that is the decision rather than a fallthrough.**
    /// `git log --name-only` prints no names for a merge commit, so an authored merge — the
    /// `adopt: the baseline after electoral-purpose` form the vocabulary asks for — arrives
    /// here with an empty path list. Absence of evidence is not a declaration of jurisdiction:
    /// reading it as `ObjectOnly` would silence the verb check on exactly the commits where
    /// two inquiry threads join, which is where it earns its keep.
    None,
}

/// The two registers a repository has.
///
/// # Why the paths are read from the corpus and not from the kuten
///
/// See [`Object`]. The kuten declares the *direction* of the arrow, which is a property of the
/// practice; the paths are a property of this repository, and they live in `[object] paths` in
/// `.yidam/config.toml`.
///
/// # The corpus register is the default, and nothing enumerates it
///
/// There is no corpus glob list. A repository that declares no object has one register and
/// every path is in it, which is what [`Registers::corpus_only`] means and why it reproduces
/// today's behaviour exactly. Declaring the corpus's own paths instead would make the
/// undeclared case ambiguous — a new top-level directory would silently leave the corpus's
/// jurisdiction — and it is the object that is the exception, in three of eighteen measured
/// repositories.
#[derive(Debug, Clone, Default)]
pub struct Registers {
    /// Globs naming the object register, as read: an exception keeps its leading `!`. No
    /// glob without one means the repository has one register.
    object: Vec<String>,
}

impl Registers {
    /// Every repository that declares no object.
    ///
    /// Every path is corpus, so [`Registers::touch`] answers `CorpusOnly` for any commit with
    /// paths and `None` for one without — and `lint --commits` reports exactly what it
    /// reported before this existed.
    pub fn corpus_only() -> Self {
        Self { object: Vec::new() }
    }

    /// `[object] paths` from `.yidam/config.toml`.
    ///
    /// A repository with no config file, or one whose `[object]` section is absent or lists
    /// no paths, gets [`Registers::corpus_only`]. So does one whose config fails to parse:
    /// this is read from many places in one run, and `lint`, `propose` and `cycle` refuse that
    /// file up front (`refuse_unloadable`), so it is not this read's to report.
    pub fn of_repo(root: &Path) -> Self {
        let paths = crate::config::Config::at(root)
            .lenient()
            .object
            .paths
            .clone();
        Self::of_globs(paths)
    }

    /// The registers a given set of object globs describes.
    ///
    /// A glob written `!pattern` is an exception (#2078): what it covers is corpus even where
    /// another glob claims it as object. Whitespace after the `!` and a trailing `/` are read
    /// as they are for any other glob, and a `!` with nothing after it is dropped.
    pub fn of_globs(object: Vec<String>) -> Self {
        Self {
            object: object
                .into_iter()
                .filter_map(|g| {
                    let g = g.trim();
                    let (bang, g) = match g.strip_prefix('!') {
                        Some(rest) => ("!", rest.trim_start()),
                        None => ("", g),
                    };
                    let g = g.trim_end_matches('/');
                    (!g.is_empty()).then(|| format!("{bang}{g}"))
                })
                .collect(),
        }
    }

    /// Whether any object path is declared at all.
    ///
    /// Exceptions alone declare nothing: they carve corpus out of an object that is not there.
    pub fn declares_object(&self) -> bool {
        self.claims().next().is_some()
    }

    /// The globs that claim paths for the object register.
    fn claims(&self) -> impl Iterator<Item = &str> {
        self.object
            .iter()
            .filter(|g| !g.starts_with('!'))
            .map(String::as_str)
    }

    /// The globs that give paths back to the corpus, without their `!`.
    fn exceptions(&self) -> impl Iterator<Item = &str> {
        self.object.iter().filter_map(|g| g.strip_prefix('!'))
    }

    /// The object globs, as read.
    pub fn globs(&self) -> &[String] {
        &self.object
    }

    /// Which register one repository-relative path falls in.
    ///
    /// **A path under `.yidam/` is corpus, whatever the globs say** (RFC-0062 §2.2). The
    /// corpus is what the vocabulary governs and what the kuten bands read, so a declaration
    /// that could claim it — `paths = ["**"]` — would empty both readings at once. The glob
    /// still claims every other path it covers.
    ///
    /// **An exception wins wherever it covers, whatever order the globs are written in**
    /// (#2078). `["web", "!web/src/feeds"]` says the site is artifact except one directory of
    /// derived files a run commits as corpus work. There is no re-inclusion beneath an
    /// exception, unlike `.gitignore`, and that is what keeps the `writes` refusal in
    /// [`crate::capabilities`] sound: it asks this question of a glob's literal prefix only,
    /// and since an exception covers everything beneath what it names, a prefix that is
    /// corpus by exception has nothing beneath it that is object.
    pub fn register_of(&self, path: &str) -> Register {
        let path = path.trim_start_matches("./");
        if path == ".yidam" || path.starts_with(".yidam/") {
            return Register::Corpus;
        }
        if self.claims().any(|g| glob_covers(g, path))
            && !self.exceptions().any(|g| glob_covers(g, path))
        {
            Register::Object
        } else {
            Register::Corpus
        }
    }

    /// Which registers a commit's paths fall in.
    pub fn touch(&self, paths: &[String]) -> Touch {
        let mut corpus = false;
        let mut object = false;
        for p in paths {
            match self.register_of(p) {
                Register::Corpus => corpus = true,
                Register::Object => object = true,
            }
        }
        match (corpus, object) {
            (true, true) => Touch::Both,
            (true, false) => Touch::CorpusOnly,
            (false, true) => Touch::ObjectOnly,
            (false, false) => Touch::None,
        }
    }
}

/// Whether `pattern` claims `path` — matching the path itself or any directory above it.
///
/// The ancestor rule is what makes `paths = ["web"]` mean the directory rather than a file
/// called `web`, which is the form anyone writing this by hand will reach for first. `web/**`
/// says the same thing explicitly and both work.
///
/// `pub(crate)` for `cmd::run`, whose `reads` and `writes` globs are the same dialect read by
/// a different consumer. One matcher, because a manifest that declared `.yidam/corpus/**` and
/// a register that read it differently would disagree about which files a step may touch.
pub(crate) fn glob_covers(pattern: &str, path: &str) -> bool {
    let pat: Vec<&str> = pattern.split('/').collect();
    let segs: Vec<&str> = path.split('/').collect();
    (1..=segs.len()).any(|n| glob_match(&pat, &segs[..n]))
}

/// Segment-wise glob match. `**` spans any number of segments, `*` any run within one.
fn glob_match(pat: &[&str], segs: &[&str]) -> bool {
    match pat.first() {
        None => segs.is_empty(),
        Some(&"**") => (0..=segs.len()).any(|skip| glob_match(&pat[1..], &segs[skip..])),
        Some(p) => match segs.first() {
            Some(s) if segment_match(p, s) => glob_match(&pat[1..], &segs[1..]),
            _ => false,
        },
    }
}

/// One segment against one pattern segment, where `*` matches any run of characters.
fn segment_match(pat: &str, seg: &str) -> bool {
    let parts: Vec<&str> = pat.split('*').collect();
    if parts.len() == 1 {
        return pat == seg;
    }
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    if !seg.starts_with(first) || !seg.ends_with(last) || seg.len() < first.len() + last.len() {
        return false;
    }
    let mut rest = &seg[first.len()..seg.len() - last.len()];
    for mid in &parts[1..parts.len() - 1] {
        match rest.find(mid) {
            Some(i) => rest = &rest[i + mid.len()..],
            None => return false,
        }
    }
    true
}

/// What kind of question this corpus should be opening.
///
/// `Coverage` is reserved and unimplemented: it needs a class to declare what its instances
/// span, which is #578 and is unscheduled. It parses, and it never diverges.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum PressureKind {
    Epistemic,
    Coverage,
}

impl PressureKind {
    /// Every kind the model names.
    ///
    /// The layer document carries the same set as a table, and a guard asserts the two agree
    /// — so a kind that exists in one place and not the other cannot ship.
    pub const ALL: &'static [Self] = &[Self::Epistemic, Self::Coverage];

    pub fn name(self) -> &'static str {
        match self {
            Self::Epistemic => "epistemic",
            Self::Coverage => "coverage",
        }
    }
}

/// The criteria a contribution is scored by — RFC-0028 §1, and #286.
///
/// # Criteria only. There is no band here, and that is a decision
///
/// Every other populated slot carries intervals measured over eighteen derived corpora, and
/// the profile's own header says *"not one of those four was chosen"*. There is no equivalent
/// measurement for a rubric: what was measured is that each criterion **discriminates** across
/// ranges, not what a good reading of one is. A band here would be a number believed because
/// it is written down, which is the failure this whole layer exists to name.
///
/// So the slot says *which* criteria this practice reads, and [`crate::score`] says what each
/// one computes. `yidam score` reports a row per criterion and no verdict.
#[derive(Debug, Clone, Deserialize)]
pub struct Rubric {
    pub criteria: Vec<String>,
}

/// What kind of question this corpus should be opening — RFC-0028 §5.
///
/// **It creates pressure toward a kind of question; it does not author one.** That is
/// RFC-0020's licence read exactly: opening a question asserts nothing the work did not
/// already assert, which is why `propose` may draft `open:` and may not draft `establish:`.
/// The slot reaches a report and nothing else.
#[derive(Debug, Clone, Deserialize)]
pub struct QuestionPressure {
    pub kind: PressureKind,
}

/// The `policy` slot, read only so that a populated one can be refused — RFC-0028 §7, as
/// amended 2026-10-02 (#1305).
///
/// **A kuten proposes no severities.** The slot was specified as a channel into RFC-0024's
/// policy layer, but that layer decides disclosure and nothing else: no override anywhere
/// changes a lint check's severity, so a proposal here had nowhere to arrive. Ignored, it would
/// be a gate loosened by a file that says it loosened one, which is worse than either.
///
/// Empty parses, because every vendored revision carries `proposes_overrides: []`. An unknown
/// key under the slot is refused, not ignored as an unknown slot is: anything written here
/// claims a severity, and a binary that cannot apply one has to say so.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct PolicySlot {
    #[serde(default)]
    proposes_overrides: Vec<yidam_core::yaml::Value>,
}

/// A kuten profile, as the vendored `kuten.yml` declares it.
///
/// Unknown keys are accepted here on purpose. The closed slot set is enforced by a guard over
/// the profiles this repository ships, not by a parse in a binary that a derived repository
/// may be running at an older version — a strict parse would turn "upstream added a slot"
/// into "this repository's kuten cannot be read".
#[derive(Debug, Clone, Deserialize)]
pub struct Profile {
    #[serde(rename = "kuten")]
    pub name: String,
    pub revision: u32,
    #[serde(default)]
    pub gloss: String,
    #[serde(default)]
    pub phases: Option<Phases>,
    #[serde(default)]
    pub vocabulary: Option<Vocabulary>,
    // No `classes` — retired at revision 2 (#692). A profile that still declares the key parses
    // and is not read, which is what an older vendored revision needs: unknown keys are ignored
    // here by design, so a repository holding revision 1 gets the two findings dropped rather
    // than a profile it cannot read.
    #[serde(default)]
    pub object: Option<Object>,
    #[serde(default)]
    pub question_pressure: Option<QuestionPressure>,
    #[serde(default)]
    pub rubric: Option<Rubric>,
    #[serde(default)]
    policy: Option<PolicySlot>,
}

impl Profile {
    /// The criteria a contribution held to this profile is scored on.
    ///
    /// **[`crate::score::Criterion::ALL`] where the profile declares none**, which is the
    /// state every repository is in: nothing retrofits a kuten into an existing corpus, and 0
    /// of 18 derived corpora hold one. The neutral arm runs the same criteria — what differs
    /// is whose selection it is, and the report says which.
    pub fn criteria(profile: Option<&Self>) -> Vec<String> {
        profile
            .and_then(|p| p.rubric.as_ref())
            .map(|r| r.criteria.clone())
            .unwrap_or_else(crate::score::Criterion::all_ids)
    }
}

impl Profile {
    /// Refuses a populated `policy` slot, and an unknown key under it. See [`PolicySlot`].
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        let profile: Self = yidam_core::yaml::from_str(text)?;
        let proposed = profile
            .policy
            .as_ref()
            .map_or(0, |p| p.proposes_overrides.len());
        anyhow::ensure!(
            proposed == 0,
            "the `policy` slot proposes {proposed} severity override(s), and a kuten proposes \
             none (RFC-0028 §7, amended 2026-10-02): nothing would apply them"
        );
        Ok(profile)
    }
}

/// What `.yidam/decisions/kuten.yml` records: the selection, and the revision vendored with it.
#[derive(Debug, Clone, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub struct Declaration {
    #[serde(rename = "kuten")]
    pub name: String,
    pub revision: u32,
}

impl Declaration {
    pub fn parse(text: &str) -> anyhow::Result<Self> {
        let declared = yidam_core::yaml::from_str(text)?;
        crate::tiers::warn_keys(crate::tiers::Kind::Kuten, text);
        Ok(declared)
    }
}

/// Every run of whitespace — newlines included — as a single space, so a phrase can be
/// matched without knowing where the paragraph it sits in was wrapped.
fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// What the *vendored* prelude could have produced.
///
/// Read from the vendored `GRAPH.md` rather than from upstream's current one, and read
/// structurally: the `phase` verb is a row in the vocabulary table, and the closed list
/// announces itself in the sentence that closes it. A repository whose prelude predates
/// either cannot have run the practice this measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Vintage {
    /// Whether the vendored vocabulary carries the `phase` verb.
    pub has_phase_verb: bool,
    /// Whether the vendored vocabulary is declared closed.
    pub vocabulary_is_closed: bool,
    /// Whether a vendored `GRAPH.md` was found at all.
    pub graph_present: bool,
}

impl Vintage {
    /// A repository with no vendored prelude to read. Every vintage-gated metric is then
    /// unanswerable rather than divergent.
    pub fn absent() -> Self {
        Self {
            has_phase_verb: false,
            vocabulary_is_closed: false,
            graph_present: false,
        }
    }

    /// Read a vendored `GRAPH.md`.
    ///
    /// The `phase` row is matched as a table cell — `| `phase` |` — and not as the bare word,
    /// which appears in this document's prose dozens of times in every vintage. A GFM table
    /// row is one line by construction, so that match cannot be broken by reflowing the
    /// document; it would be broken by a formatter that drops the leading pipe, or by a
    /// column inserted before `Verb`, and neither has ever happened here.
    ///
    /// The closed list is matched on the sentence that declares it closed, but against the
    /// document with its whitespace collapsed rather than line by line. Matching the raw text
    /// was the shipped behaviour and it read `false` against this template's own prelude and
    /// all eighteen derived corpora: the sentence had been rewrapped so that `This` ended one
    /// line and `list is closed:` began the next, and `contains` sees the newline. The
    /// sentence is prose and will be rewrapped again, so nothing that treats a line break as
    /// significant can hold. Collapsing first makes the match indifferent to where the
    /// paragraph happens to break.
    pub fn read(graph_md: &str) -> Self {
        let has_phase_verb = graph_md
            .lines()
            .any(|l| l.trim_start().starts_with("| `phase`"));
        let vocabulary_is_closed = collapse_whitespace(graph_md).contains("This list is closed");
        Self {
            has_phase_verb,
            vocabulary_is_closed,
            graph_present: true,
        }
    }

    pub fn of_repo(root: &Path) -> Self {
        let path = root.join(".yidam/.vendor/prelude/GRAPH.md");
        match std::fs::read_to_string(path) {
            Ok(text) => Self::read(&text),
            Err(_) => Self::absent(),
        }
    }
}

/// What a repository's own history and working tree show.
///
/// A plain struct rather than a set of methods on a repository, so the six shapes that
/// defined the `inquiry` cluster can be stated as data and run through [`compare`].
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub struct Measurement {
    /// Commits with an authored subject in the corpus register — git-generated merge
    /// subjects are excluded, because nobody chose their verb, and so is every commit that
    /// touches only `[object] paths` (RFC-0062).
    ///
    /// **Every commit field here counts the scoped population.** The bands read these
    /// fields, and the bands judge what the vocabulary governs, which is the population
    /// `lint --commits` reports on. Each unscoped figure is the field plus its `object_only_`
    /// twin. A repository that declares no object has every twin at 0, so its reading is
    /// what it was before the scoping existed.
    pub commits: usize,
    /// Commits that settle a phase — counted with [`settles_a_phase`], which reads the base
    /// verb and so counts `phase(x):` alongside `phase:`.
    pub phase_commits: usize,
    /// Commits whose leading verb is outside the closed vocabulary.
    ///
    /// **Register-scoped, as `lint --commits` is.** RFC-0028 §4 (A3) once left this whole,
    /// on two grounds that RFC-0062 measured again. *Zero commits change register* stopped
    /// being true when three corpora declared `[object] paths`: 1,432 of city-engine's 5,048
    /// authored commits are object-only, and they carried its 0.286 to 0.004.
    ///
    /// *A band-checked quantity settable from config* is still true, and it is bounded
    /// rather than refused. A commit touching `.yidam/` is always corpus
    /// ([`Registers::register_of`]), and a commit with no paths stays corpus, so only an
    /// off-vocabulary commit whose every path lies outside `.yidam/` can be declared away.
    /// The best case any declaration can reach moves no measured corpus into a band its held
    /// declaration fails (RFC-0062 §2.3). The declaration is a committed file, and the
    /// verdict prints the object-only counts beside the scoped share, so the lever is never
    /// pulled silently.
    pub off_vocabulary_commits: usize,
    /// How many of [`Self::off_vocabulary_commits`] are a **recognised verb wearing a
    /// conventional-commits scope** — `phase(a-flat-grant):` rather than a coinage.
    ///
    /// A strict subset, never a second population: every commit counted here is counted
    /// there too, and subtracting it would be the suffix-stripping `split_scope` forbids.
    /// It exists so the divergence can say which of the two mistakes it found (#673). One
    /// derived repository's 49% was 80 suffixed verbs and 130 genuine coinages, and a
    /// reader shown only the 49% concludes the vocabulary is being ignored when most of the
    /// distance is one punctuation habit.
    ///
    /// `#[serde(default)]` for the reason [`Self::open_questions`] carries it: a profile
    /// vendored before this field existed must keep parsing, and zero is the honest reading
    /// of a member measured before anyone counted this.
    #[serde(default)]
    pub suffixed_commits: usize,
    /// Authored commits left out of every count above because each of their paths lies in
    /// `[object] paths` (RFC-0062 §2.4). Zero when no object is declared.
    ///
    /// `#[serde(default)]`, as [`Self::suffixed_commits`] carries it: a fixture or a
    /// recorded member row from before the scoping parses with 0, which is what a repository
    /// with no object declared measures.
    #[serde(default)]
    pub object_only_commits: usize,
    /// The phase commits among [`Self::object_only_commits`].
    #[serde(default)]
    pub object_only_phase_commits: usize,
    /// The off-vocabulary commits among [`Self::object_only_commits`].
    #[serde(default)]
    pub object_only_off_vocabulary_commits: usize,
    /// The suffixed commits among [`Self::object_only_off_vocabulary_commits`], so
    /// [`Self::suffixed_commits`] stays a subset of the off-vocabulary count on both readings.
    #[serde(default)]
    pub object_only_suffixed_commits: usize,
    /// Instance nodes in the corpus.
    pub nodes: usize,
    /// Median instance node length, in lines — **of the whole file**, not of the node's
    /// prose. See [`Measurement::median_node_lines`]'s reading in `compare` for why the
    /// unit is named wherever this is shown. `None` when there are no nodes.
    pub median_node_lines: Option<f64>,
    /// Instance nodes the corpus currently holds open as questions.
    ///
    /// **Corpus state, and deliberately not `open:` commits.** RFC-0028 §5's example rule
    /// counts commits; measured over the six repositories that defined this profile, two of
    /// them — bitlocker and hermetic-ch — have **zero** `open:` commits while holding 27 and
    /// 15 open-tagged corpus files. A rule that reports divergence against two of its own
    /// defining members is what §9 calls a wrong extraction.
    ///
    /// Counted with [`crate::claims::has_open_claim`], which is the predicate
    /// `yidam open-questions`, `due` and the MCP server already share. A second notion of
    /// what an open question is would be a second answer to a settled question.
    #[serde(default)]
    pub open_questions: usize,
}

impl Measurement {
    /// The same history counted whole: every `object_only_` twin folded back into its scoped
    /// field, and the twins zeroed.
    ///
    /// `yidam cohort` reads this one. Its `commit-vocabulary` norm says it counts whole
    /// rather than register-scoped. Its trajectory indexes every authored commit, so the
    /// head and the `authored` beside a member stay one number. RFC-0062 scopes the bands,
    /// which judge a corpus, and not the cohort, which compares repositories as they stand.
    pub fn whole(self) -> Self {
        Self {
            commits: self.commits + self.object_only_commits,
            phase_commits: self.phase_commits + self.object_only_phase_commits,
            off_vocabulary_commits: self.off_vocabulary_commits
                + self.object_only_off_vocabulary_commits,
            suffixed_commits: self.suffixed_commits + self.object_only_suffixed_commits,
            object_only_commits: 0,
            object_only_phase_commits: 0,
            object_only_off_vocabulary_commits: 0,
            object_only_suffixed_commits: 0,
            ..self
        }
    }

    fn share(part: usize, whole: usize) -> Option<f64> {
        (whole > 0).then(|| part as f64 / whole as f64)
    }

    pub fn phase_share(&self) -> Option<f64> {
        Self::share(self.phase_commits, self.commits)
    }

    pub fn off_vocabulary_share(&self) -> Option<f64> {
        Self::share(self.off_vocabulary_commits, self.commits)
    }

    pub fn nodes_per_commit(&self) -> Option<f64> {
        Self::share(self.nodes, self.commits)
    }
}

/// How one measured value stands against what the kuten declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    /// Measured, and inside the declared band.
    Conforming,
    /// Measured, and outside it. A question, never a defect.
    Divergent,
    /// The vendored prelude could not have produced this metric. **Never divergence.**
    Vintage,
    /// Nothing to measure — no commits, no nodes, or the kuten declares no band.
    Unmeasurable,
}

impl Verdict {
    pub fn tag(self) -> &'static str {
        match self {
            Self::Conforming => "ok",
            Self::Divergent => "diverges",
            Self::Vintage => "vintage",
            Self::Unmeasurable => "unmeasured",
        }
    }
}

/// One metric, read against one declared band.
#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    /// The slot the band belongs to — `phases`, `vocabulary`, `classes`.
    pub slot: &'static str,
    /// Stable identifier for the metric. A consumer keys on this; the prose may change.
    pub metric: &'static str,
    pub verdict: Verdict,
    /// What the kuten declares, as a reader would write it.
    pub declared: String,
    /// What this repository shows.
    pub measured: String,
    /// The question a person is being asked, where there is one.
    pub question: Option<String>,
}

/// One band, and everything needed to read a measurement against it.
///
/// A struct rather than eight parameters, and it also puts the four metrics' declarations
/// side by side where the vintage gate on two of them is visible as a difference.
struct Metric {
    slot: &'static str,
    /// Stable identifier. A consumer keys on this.
    id: &'static str,
    band: Band,
    /// Whether the vendored prelude could have produced this metric at all. `None` where the
    /// question does not arise — node shape is measurable at every vintage.
    vintage: Option<VintageGate>,
    /// How the measured value is written for a reader.
    render: fn(f64) -> String,
    /// How this metric's **band** is written, in the same unit as the value.
    ///
    /// Paired with [`Self::render`] rather than universal, which is the half of #696 that is
    /// not about precision. A row read `declared 0.12–0.27  measured 12%` — two halves of one
    /// comparison in two different units, because the band came from [`Band::describe`] and
    /// the value from a per-metric renderer. That is still the fallback for a band no metric
    /// owns; it is no longer what a metric's row is built from.
    render_band: fn(Band) -> String,
    /// The question a person is asked when the value falls outside the band. Takes the
    /// rendered value and the rendered band.
    question: fn(&str, &str) -> String,
}

/// Which side of a band a divergent value fell on.
///
/// Rendered into `measured` on divergence, and it is what makes the row **provably** unable to
/// contradict its own verdict. Precision alone cannot: `{:.2}` of 0.49999 is "0.50", and any
/// finite precision has a value that rounds onto the endpoint from outside it. Sharpening the
/// renderer shrinks the window by about 100x; saying *which side* closes it (#696).
fn relation(band: Band, value: f64) -> &'static str {
    match value < band.low {
        true => "below",
        false => "above",
    }
}

/// A vintage precondition: whether it holds, and what to say when it does not.
struct VintageGate {
    holds: bool,
    reason: &'static str,
}

impl Metric {
    fn read(&self, measured: Option<f64>) -> Finding {
        let declared = (self.render_band)(self.band);
        if let Some(gate) = &self.vintage {
            if !gate.holds {
                return Finding {
                    slot: self.slot,
                    metric: self.id,
                    verdict: Verdict::Vintage,
                    declared,
                    measured: gate.reason.to_string(),
                    question: None,
                };
            }
        }
        let Some(value) = measured else {
            return Finding {
                slot: self.slot,
                metric: self.id,
                verdict: Verdict::Unmeasurable,
                declared,
                measured: "nothing to measure".to_string(),
                question: None,
            };
        };
        let shown = (self.render)(value);
        let holds = self.band.holds(value);
        // On divergence the value carries which side it fell on. `holds` compares the `f64`
        // and `shown` is rounded, so without this a row could report a value that reads as
        // inside the band it is being reported outside of — the table row and the prose
        // question both, and `--format json` too, where a consumer parsing `measured` back and
        // re-testing it reaches the opposite verdict (#696).
        let measured = match holds {
            true => shown.clone(),
            false => format!("{shown} ({} {})", relation(self.band, value), {
                let edge = match value < self.band.low {
                    true => self.band.low,
                    false => self.band.high,
                };
                (self.render)(edge)
            }),
        };
        Finding {
            slot: self.slot,
            metric: self.id,
            verdict: if holds {
                Verdict::Conforming
            } else {
                Verdict::Divergent
            },
            question: (!holds).then(|| (self.question)(&measured, &declared)),
            declared,
            measured,
        }
    }
}

/// The question-pressure finding — RFC-0028 §5.
///
/// **A second construction path into [`Finding`], and deliberately not a second finding
/// type.** [`Metric::read`] answers one question — *is this number inside that interval* —
/// and question pressure is not that shape: what the kuten declares is a **kind**, and what
/// the repository shows is a count of open questions. `Finding` is already band-agnostic
/// (`declared` and `measured` are both `String`), so the consumer keying on `metric` and
/// `verdict` sees one report and not two, and no new [`Verdict`] variant is needed.
fn question_pressure_finding(pressure: &QuestionPressure, m: &Measurement) -> Finding {
    let finding = |verdict, measured: String, question| Finding {
        slot: "question_pressure",
        metric: "question-pressure",
        verdict,
        declared: pressure.kind.name().to_string(),
        measured,
        question,
    };

    // Reserved, and it never diverges. A corpus can only be pressed to open *coverage*
    // questions once a class can declare what its instances span, and that is #578 —
    // unscheduled, on the record. Naming the state is the whole of this epic's interface to
    // it; reporting a corpus as divergent against an unimplemented rule would be worse than
    // reporting nothing.
    if pressure.kind == PressureKind::Coverage {
        return finding(
            Verdict::Unmeasurable,
            "reserved and unimplemented — a class cannot yet declare what its instances span \
             (#578)"
                .to_string(),
            None,
        );
    }

    // No history is not a corpus that has stopped asking. It is a corpus with nothing to
    // read, and that is `Unmeasurable` here exactly as it is for every band.
    if m.commits == 0 {
        return finding(
            Verdict::Unmeasurable,
            "nothing to measure".to_string(),
            None,
        );
    }

    if m.open_questions > 0 {
        return finding(
            Verdict::Conforming,
            format!("{} open", m.open_questions),
            None,
        );
    }

    finding(
        Verdict::Divergent,
        "none open".to_string(),
        Some(format!(
            "this corpus holds no open question across {} commits, against a declared pressure \
             toward {} ones. What is this corpus currently unsure of — and is the answer that \
             its questions are settled, or that they are being asked somewhere the corpus \
             cannot see?",
            m.commits,
            pressure.kind.name()
        )),
    )
}

/// A share, as a reader meets it. One decimal, because the verdict compares an `f64`: at
/// `{:.0}%` a phase share of 0.1151 rendered "12%" against a band whose floor is 12%, and the
/// row reported a value that reads as inside the band it was being reported outside of.
///
/// One decimal shrinks that window by 10x rather than closing it — 0.11999 still renders
/// "12.0%" — which is why [`Metric::read`] also names the side on divergence. Precision is the
/// half that makes the number *useful*; the relation is the half that makes it honest.
pub(crate) fn percent(v: f64) -> String {
    format!("{:.1}%", v * 100.0)
}

/// A share band, in the unit its values are rendered in.
///
/// Whole percents: a band is a declaration somebody wrote, and `0.12` was written as *twelve
/// percent*. The values carry the decimal because they are measurements.
pub fn percent_band(b: Band) -> String {
    format!("{:.0}%–{:.0}%", b.low * 100.0, b.high * 100.0)
}

// `two_places` and `lines` rendered the two `classes` values and went with them (#692). A
// metric's renderer is per-metric by construction, so a retired band takes its renderer out of
// the binary rather than leaving one nothing calls.

/// Read a repository against its declared kuten. **Pure, and total.**
///
/// Every band the profile declares produces exactly one finding, including the ones that
/// conform: a metric that vanishes when it agrees cannot be told from one that was never
/// read. A slot the profile leaves unpopulated produces no finding at all — that is the
/// difference between *this practice makes no claim here* and *this repository was not
/// measured*.
///
/// One finding is not band-shaped: `question_pressure` declares a **kind**, and it is built
/// by [`question_pressure_finding`] rather than by [`Metric::read`]. It carries the same four
/// verdicts as every other finding, and adds none.
pub fn compare(profile: &Profile, m: &Measurement, vintage: &Vintage) -> Vec<Finding> {
    let mut out = Vec::new();

    if let Some(phases) = &profile.phases {
        out.push(
            Metric {
                slot: "phases",
                id: "phase-commit-share",
                band: phases.commit_share,
                vintage: Some(VintageGate {
                    holds: vintage.has_phase_verb,
                    reason: "the vendored prelude has no `phase` verb, so no phase here could \
                             ever have been settled with one",
                }),
                render: percent,
                render_band: percent_band,
                question: |got, want| {
                    format!(
                        "{got} of commits settle a phase, against {want}. Is this corpus still \
                         bounding its work into phases?"
                    )
                },
            }
            .read(m.phase_share()),
        );
    }

    if let Some(vocabulary) = &profile.vocabulary {
        // Built, then annotated. `Metric::question` is a plain fn pointer — deliberately, so
        // a metric's prose cannot close over the repository being read — and the suffixed
        // count is a fact about *this* history. Appending after the fact keeps the band
        // logic identical for every metric and puts the one exception in view (#673).
        let mut finding = Metric {
            slot: "vocabulary",
            id: "off-vocabulary-share",
            band: vocabulary.off_vocabulary_share,
            vintage: Some(VintageGate {
                holds: vintage.vocabulary_is_closed,
                reason: "the vendored prelude does not close the vocabulary, so no commit \
                         here is outside it",
            }),
            render: percent,
            render_band: percent_band,
            question: |got, want| {
                format!(
                    "{got} of commits use a verb outside the vocabulary, against {want}. Are \
                     those commits this corpus's work, or an artifact's?"
                )
            },
        }
        .read(m.off_vocabulary_share());

        // Only where a person is already being asked something. A conforming corpus is not
        // handed a breakdown of a number that agrees with its band, and a vintage-gated one
        // has no measurement to break down.
        if let (Some(q), 1..) = (finding.question.as_mut(), m.suffixed_commits) {
            let n = m.suffixed_commits;
            let commits = if n == 1 { "commit" } else { "commits" };
            let _ = write!(
                q,
                " {n} of those {commits} carry a verb that *is* in the vocabulary wearing a \
                 conventional-commits scope, which GRAPH.md forbids — those are a spelling \
                 to repair, not a vocabulary being ignored."
            );
        }
        out.push(finding);
    }

    // The two `classes` metrics stood here, and their own question said what was wrong with
    // them: *"nodes per commit halves over a repository's life, so read it against this
    // repository's age."* Nothing did — the reader was asked to make the correction the band
    // needed in order to mean anything, by hand, every time. #692 measured what that costs and
    // the bands are retired; `m.nodes_per_commit()` and `m.median_node_lines` are still
    // reported under `measurement`, judged by nobody.

    if let Some(pressure) = &profile.question_pressure {
        out.push(question_pressure_finding(pressure, m));
    }

    out
}

pub use crate::coupling::{Coupling, Links, Reach};

/// The whole answer `yidam kuten check` gives.
#[derive(Debug, Serialize)]
pub struct Report {
    /// Whether this repository holds a kuten at all. **`false` is a supported state**, and
    /// was every one of the eighteen corpora A0 measured.
    pub held: bool,
    /// The kuten named by the decision record.
    pub name: Option<String>,
    /// The revision the decision record names.
    pub declared_revision: Option<u32>,
    /// The revision of the profile actually vendored.
    pub vendored_revision: Option<u32>,
    /// Whether those two disagree. A comparison across revisions is annotated, never
    /// silently made — the harness refuses a cross-`PROTOCOL_VERSION` diff for this reason.
    pub revision_skew: bool,
    /// Why there is nothing to compare, when there is nothing to compare.
    pub unresolved: Option<String>,
    pub vintage: Vintage,
    pub measurement: Measurement,
    pub findings: Vec<Finding>,
    /// Whether every measured metric conforms. Not an exit code: this command exits zero.
    pub conforming: bool,
    /// The links between the corpus and the artifact beside it (A6, #577). `None` where no
    /// `[object] paths` are declared or the corpus is declared `projected`.
    ///
    /// Read whether or not a kuten is held. The object paths are a fact about the
    /// repository, not the practice (Erratum 5), and one of the two object-coupled corpora
    /// declares paths with no kuten.
    pub coupling: Option<Coupling>,
}

impl Report {
    /// A repository that holds no kuten, and says so.
    pub fn unheld(measurement: Measurement, vintage: Vintage) -> Self {
        Self {
            held: false,
            name: None,
            declared_revision: None,
            vendored_revision: None,
            revision_skew: false,
            unresolved: None,
            vintage,
            measurement,
            findings: Vec::new(),
            conforming: true,
            coupling: None,
        }
    }
}

// ── reading a repository ──────────────────────────────────────────────────────

pub fn decision_path(root: &Path) -> PathBuf {
    root.join(DECISION_PATH)
}

pub fn profile_path(root: &Path, name: &str) -> PathBuf {
    root.join(VENDORED_DIR).join(name).join("kuten.yml")
}

/// The kuten this repository declared, if it declared one.
///
/// A missing record is the supported no-kuten state and not an error. A malformed one is an
/// error a person should see, and is reported rather than swallowed.
pub fn read_declaration(root: &Path) -> anyhow::Result<Option<Declaration>> {
    let path = decision_path(root);
    if !path.exists() {
        return Ok(None);
    }
    parse_declaration(&std::fs::read_to_string(&path)?, &path.display()).map(Some)
}

/// The decision record in `text`, which was read from `at`.
pub(crate) fn parse_declaration(
    text: &str,
    at: &dyn std::fmt::Display,
) -> anyhow::Result<Declaration> {
    Declaration::parse(text)
        .map_err(|e| anyhow::anyhow!("{at} is not a kuten decision record: {e}"))
}

/// Every kuten profile vendored in this repository, by directory name, sorted.
///
/// **Discovered, never listed.** The vendor step copies the whole `yidam/prelude/` tree
/// (`cp -R`), so a profile added upstream arrives in a derived repository without anything
/// here being told about it. A command offering a hardcoded set would go on offering
/// yesterday's, and the one thing a corpus adopting a practice must be able to see is what it
/// actually holds.
pub fn vendored_profiles(root: &Path) -> Vec<String> {
    let dir = root.join(VENDORED_DIR);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut out: Vec<String> = entries
        .filter_map(Result::ok)
        .filter(|e| e.path().join("kuten.yml").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    out.sort();
    out
}

/// The vendored profile the declaration names.
pub fn read_profile(root: &Path, name: &str) -> anyhow::Result<Option<Profile>> {
    let path = profile_path(root, name);
    if !path.exists() {
        return Ok(None);
    }
    let pin = crate::newer::PinAt::Disk(root.to_path_buf());
    parse_profile(&std::fs::read_to_string(&path)?, &path.display(), &pin).map(Some)
}

/// The profile in `text`, which was read from `at`. `pin` is the holding repository's, which names
/// the release the profile was vendored from (#2749).
pub(crate) fn parse_profile(
    text: &str,
    at: &dyn std::fmt::Display,
    pin: &crate::newer::PinAt,
) -> anyhow::Result<Profile> {
    Profile::parse(text).map_err(|e| {
        let newer = e
            .downcast_ref::<yidam_core::yaml::Error>()
            .and_then(|refused| crate::newer::cause(refused, pin));
        let refused = anyhow::anyhow!("{at} is not a kuten profile: {e}");
        crate::newer::explained(refused, newer)
    })
}

/// Which way the held kuten says the arrow between corpus and object runs.
///
/// `authored` wherever nothing says otherwise: no kuten, no vendored profile, an unpopulated
/// `object` slot, or a declaration or profile that does not parse. That is the default the
/// slot itself carries, and an unreadable kuten is `doctor`'s and `kuten check`'s to report,
/// not a reason for a reader of the direction to change what it reads.
pub fn declared_direction(root: &Path) -> Direction {
    let Ok(Some(declaration)) = read_declaration(root) else {
        return Direction::Authored;
    };
    let Ok(Some(profile)) = read_profile(root, &declaration.name) else {
        return Direction::Authored;
    };
    profile.object.map(|o| o.direction).unwrap_or_default()
}

/// Whether this commit settles a phase — the base verb, with a `(scope)` suffix ignored.
///
/// **The one count in this repository that looks past the suffix, and the reason is that it
/// is the one asking a different question.** `phase-commit-share` asks *is this corpus still
/// bounding its work into phases* — a question about practice. `off-vocabulary-share` and
/// `lint --commits` ask *is the verb spelled the way GRAPH.md closed the list* — a question
/// about conformance. `phase(section-nine): …` settles a phase and is spelled wrong; both
/// are true, and one parse answering both made them contradict each other.
///
/// The contradiction was field-visible (#691). A derived corpus wrote 73 `phase(x):` commits
/// and 2 bare `phase:` ones, and `kuten check` told it **0% of commits settle a phase** in
/// the same binary, in the same repository, in which `yidam phases` listed 22 in flight and
/// `due` reported them healthy — because the strict count read 2/430 where the base verb
/// reads 75/430, which is inside the declared 0.12–0.27. Worse, the same 73 commits were
/// counted twice in opposite directions: absent from the phase share *and* driving a 49%
/// off-vocabulary divergence. Two of the four divergences that corpus was shown were one
/// suffix.
///
/// This is also the reading every sibling surface already takes. `yidam phases` walks
/// `phase/*` refs, `due` clocks those refs, and the branch model in `PHASES.md` never sees a
/// subject line at all — none of the three has ever cared how the settling commit was
/// spelled, and the band was the only surface that did.
///
/// **This is not "strip scopes before matching a verb".** That rule is what
/// [`crate::git::subjects::split_scope`] warns against and what A0's extraction script
/// did by accident (#644); it would silently file an operational commit as Epistemic and
/// take `lint --commits` quiet on a form GRAPH.md forbids. Nothing about recognition moves:
/// `verb_of` is untouched, `is_recognized_verb` never sees a split verb, and the very
/// commits this counts are still reported off-vocabulary by the check beside it.
pub(crate) fn settles_a_phase(verb: &str) -> bool {
    match crate::git::subjects::split_scope(verb) {
        Some((base, _)) => base == "phase",
        None => verb == "phase",
    }
}

/// Measure a repository: its authored history, and the corpus it has accreted.
///
/// The commit half goes through the same reader **and the same merge predicate** that
/// `lint --commits` uses, so the two cannot disagree about what a verb is or which merge
/// subjects git wrote rather than a person. A second copy of `is_merge` here would be a
/// second answer to a question the model already settled — a bare `Merge <ref>` is
/// git-generated and a `phase: …` merge is not, and one repository wrote ten of the first.
///
/// The two counts taken off that one reading then diverge on purpose, and only here:
/// `off_vocabulary_commits` reads the verb as parsed, and `phase_commits` goes through
/// [`settles_a_phase`]. A commit can be both — that is the intended reading of `phase(x): …`
/// and not a defect, and it is pinned as one fact rather than two so the two questions
/// cannot be re-merged quietly.
///
/// The corpus half walks the instances once and asks two questions of each: how long it is,
/// and whether it is an open question. The second goes through
/// [`crate::claims::has_open_claim`] — **the** open-question predicate, already shared by
/// `yidam open-questions`, `due`, `lint --history` and the MCP server, and frozen in
/// `sdks/parity/mcp/tools.json`. A count of open questions computed any other way here would
/// be a fifth answer to a question that has exactly one.
///
/// `subjects` is the whole history, which the caller reads because only it can say that git did
/// not answer: a history that was not read is not one with no commits (#3175).
pub(crate) fn measure(root: &Path, subjects: &[crate::git::subjects::Subject]) -> Measurement {
    let authored: Vec<&crate::git::subjects::Subject> = subjects
        .iter()
        .filter(|s| !crate::git::subjects::is_merge(&s.text, s.parents))
        .collect();

    let read = crate::corpus::Corpus::open(root);
    let fields = crate::claims::ClaimFields::load(read.dir());
    let mut lines: Vec<usize> = Vec::new();
    let mut open_questions = 0usize;
    // One read of each node, where this loop used to open every file twice — once to count
    // its lines and once to parse it (#925). A `Node` carries the bytes it was parsed from,
    // so the line count is a count of what is already in hand.
    for node in read.nodes() {
        lines.push(node.text.lines().count());
        let label = node.inst.label.clone().unwrap_or_default();
        let class = node.inst.class.clone().unwrap_or_default();
        if crate::claims::has_open_claim(&label, &node.text, fields.for_class(&class)) {
            open_questions += 1;
        }
    }
    lines.sort_unstable();

    Measurement {
        nodes: lines.len(),
        median_node_lines: median(&lines),
        open_questions,
        ..commit_measurement(&authored, &Registers::of_repo(root))
    }
}

/// The commit half of a [`Measurement`], over subjects a caller has already reduced to its
/// population — every authored commit for [`measure`], the authored non-`regen:` ones for
/// `yidam practice`. The corpus half is zeroed: a history can be re-read at any commit it
/// contains, and the working tree's corpus state cannot.
///
/// `registers` splits that population once more. A commit whose every path lies in the
/// object register is counted only in the `object_only_` fields, and every other commit —
/// corpus, both, or no paths at all, which is every merge — in the scoped ones. It is the
/// split `lint --commits` reports on, so a range gets one reading on every surface that
/// judges the vocabulary (RFC-0062 §2.1). [`measure`] passes the working tree's
/// [`Registers::of_repo`]; `yidam practice` passes the registers each point's own tree
/// declared. Registers that declare no object put every commit in scope.
pub(crate) fn commit_measurement(
    authored: &[&crate::git::subjects::Subject],
    registers: &Registers,
) -> Measurement {
    let (object_only, scoped): (Vec<_>, Vec<_>) = authored
        .iter()
        .copied()
        .partition(|s| registers.touch(&s.paths) == Touch::ObjectOnly);
    let counts = CommitCounts::of(&scoped);
    let dropped = CommitCounts::of(&object_only);
    Measurement {
        commits: counts.commits,
        phase_commits: counts.phase,
        off_vocabulary_commits: counts.off_vocabulary,
        suffixed_commits: counts.suffixed,
        object_only_commits: dropped.commits,
        object_only_phase_commits: dropped.phase,
        object_only_off_vocabulary_commits: dropped.off_vocabulary,
        object_only_suffixed_commits: dropped.suffixed,
        nodes: 0,
        median_node_lines: None,
        open_questions: 0,
    }
}

/// The four commit counts of one population, so the scoped and object-only halves of
/// [`commit_measurement`] are counted by one function and cannot drift apart.
struct CommitCounts {
    commits: usize,
    phase: usize,
    off_vocabulary: usize,
    suffixed: usize,
}

impl CommitCounts {
    fn of(subjects: &[&crate::git::subjects::Subject]) -> Self {
        let off: Vec<_> = subjects
            .iter()
            .filter(|s| !yidam_core::git::is_recognized_verb(&s.verb))
            .collect();
        Self {
            commits: subjects.len(),
            phase: subjects.iter().filter(|s| settles_a_phase(&s.verb)).count(),
            off_vocabulary: off.len(),
            // The same predicate `lint --commits` uses to word its finding, so the gate and
            // the reading cannot disagree about which off-vocabulary commits are a suffix.
            // Taken over `off` so this stays a subset of the count above by construction
            // rather than by the two filters happening to agree.
            suffixed: off
                .iter()
                .filter(|s| {
                    crate::git::subjects::split_scope(&s.verb)
                        .is_some_and(|(base, _)| yidam_core::git::is_recognized_verb(base))
                })
                .count(),
        }
    }
}

/// The median of a sorted slice, averaging the two middles on an even count.
fn median(sorted: &[usize]) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    let mid = sorted.len() / 2;
    Some(if sorted.len() % 2 == 1 {
        sorted[mid] as f64
    } else {
        (sorted[mid - 1] + sorted[mid]) as f64 / 2.0
    })
}

/// Assemble the report for `root`.
pub fn check(root: &Path) -> anyhow::Result<Report> {
    let mut report = verdict(root)?;
    report.coupling = crate::coupling::measure(root);
    Ok(report)
}

/// Everything [`check`] reports except the coupling, which every arm shares.
fn verdict(root: &Path) -> anyhow::Result<Report> {
    let read = crate::git::asked::asked(root, crate::git::subjects::read_subjects(root, &[]));
    let subjects = read.context("git could not be asked for this repository's commits")?;
    let measurement = measure(root, &subjects);
    let vintage = Vintage::of_repo(root);

    let Some(declaration) = read_declaration(root)? else {
        return Ok(Report::unheld(measurement, vintage));
    };

    let Some(profile) = read_profile(root, &declaration.name)? else {
        return Ok(Report {
            held: true,
            name: Some(declaration.name.clone()),
            declared_revision: Some(declaration.revision),
            vendored_revision: None,
            revision_skew: false,
            unresolved: Some(format!(
                "{} names `{}`, and no profile is vendored at {}",
                DECISION_PATH,
                declaration.name,
                profile_path(Path::new(""), &declaration.name).display()
            )),
            vintage,
            measurement,
            findings: Vec::new(),
            conforming: true,
            coupling: None,
        });
    };

    let findings = compare(&profile, &measurement, &vintage);
    let conforming = !findings.iter().any(|f| f.verdict == Verdict::Divergent);
    Ok(Report {
        held: true,
        name: Some(profile.name.clone()),
        declared_revision: Some(declaration.revision),
        vendored_revision: Some(profile.revision),
        revision_skew: declaration.revision != profile.revision,
        unresolved: None,
        vintage,
        measurement,
        findings,
        conforming,
        coupling: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inquiry() -> Profile {
        Profile::parse(
            "kuten: inquiry\nrevision: 1\n\
             phases:\n  types: [Investigation]\n  commit_share: {low: 0.12, high: 0.27}\n\
             vocabulary:\n  verbs: [establish]\n  off_vocabulary_share: {low: 0.0, high: 0.02}\n\
             classes:\n  nodes_per_commit: {low: 0.50, high: 1.12}\n  median_node_lines: {low: 35, high: 62}\n",
        )
        .expect("the fixture profile parses")
    }

    fn current() -> Vintage {
        Vintage {
            has_phase_verb: true,
            vocabulary_is_closed: true,
            graph_present: true,
        }
    }

    /// A profile that also declares the two kind-shaped slots A3 populates.
    fn inquiry_with_pressure(kind: &str) -> Profile {
        Profile::parse(&format!(
            "kuten: inquiry\nrevision: 1\n\
             object:\n  direction: authored\n\
             question_pressure:\n  kind: {kind}\n"
        ))
        .expect("the fixture profile parses")
    }

    /// A repository sitting on the middle of every band.
    fn conformant() -> Measurement {
        Measurement {
            commits: 100,
            phase_commits: 20,
            off_vocabulary_commits: 0,
            suffixed_commits: 0,
            nodes: 80,
            median_node_lines: Some(48.0),
            open_questions: 6,
            ..Measurement::default()
        }
    }

    /// The live numbers from `allen-county-ohio` on 2026-09-07, as #696 records them, with the
    /// phase count varied. 171 of 1,372 is 0.124636 and conforms; 164 is 0.119534 and diverges.
    fn allen_county(phase_commits: usize) -> Measurement {
        Measurement {
            commits: 1372,
            phase_commits,
            off_vocabulary_commits: 2,
            // Zero, not because the repository has none, but because #673's suffix breakdown
            // is a clause appended to a question and these assertions are about the number in
            // front of it. A non-zero count would exercise that clause and say nothing about
            // rendering.
            suffixed_commits: 0,
            nodes: 683,
            median_node_lines: Some(64.0),
            open_questions: 448,
            ..Measurement::default()
        }
    }

    fn finding_for<'a>(f: &'a [Finding], metric: &str) -> &'a Finding {
        f.iter()
            .find(|f| f.metric == metric)
            .unwrap_or_else(|| panic!("a `{metric}` finding"))
    }

    /// **The defect, at its sharpest.** One repository, two phase counts seven apart, opposite
    /// verdicts — and at `{:.0}%` both rendered "12%". A reader given the report could not tell
    /// the conforming reading from the divergent one, and neither could a consumer parsing
    /// `measured` back out of the JSON.
    ///
    /// This is the assertion the precision half of #696 answers to: revert `percent` to `{:.0}%`
    /// and it goes red.
    #[test]
    fn two_readings_with_opposite_verdicts_cannot_render_the_same_number() {
        let profile = inquiry();
        let divergent = compare(&profile, &allen_county(164), &current());
        let conforming = compare(&profile, &allen_county(171), &current());

        let a = finding_for(&divergent, "phase-commit-share");
        let b = finding_for(&conforming, "phase-commit-share");
        assert_eq!(a.verdict, Verdict::Divergent, "{a:?}");
        assert_eq!(b.verdict, Verdict::Conforming, "{b:?}");
        assert_ne!(
            a.measured, b.measured,
            "0.119534 and 0.124636 render alike, so the display has less resolution than the \
             verdict and no reader can tell the two apart"
        );
        // And the number itself differs, not merely a suffix one of them carries.
        let number = |f: &Finding| {
            f.measured
                .split_whitespace()
                .next()
                .expect("a rendered value")
                .to_string()
        };
        assert_ne!(number(a), number(b), "{a:?} vs {b:?}");
    }

    /// A divergent row may not read as inside the band it is being reported outside of.
    ///
    /// Swept across #696's contradiction windows — the values where the rounded display lands
    /// on or inside an endpoint the `f64` comparison put it outside. Precision alone cannot
    /// close these: any finite precision has a value that rounds onto the endpoint from
    /// outside. Naming the side does, so that is what is asserted.
    #[test]
    fn a_divergent_row_names_the_side_it_fell_on() {
        let profile = inquiry();
        // (phase commits, off-vocabulary commits, out of 10,000) — each pair puts exactly one
        // metric just outside its band, inside the window where the rendering rounds inward.
        let cases = [
            ("phase-commit-share", 1195usize, 0usize, "below"),
            ("phase-commit-share", 1199, 0, "below"),
            ("phase-commit-share", 2701, 0, "above"),
            ("phase-commit-share", 2704, 0, "above"),
            ("off-vocabulary-share", 2000, 201, "above"),
            ("off-vocabulary-share", 2000, 204, "above"),
        ];
        for (metric, phase_commits, off_vocabulary_commits, side) in cases {
            let m = Measurement {
                commits: 10_000,
                phase_commits,
                off_vocabulary_commits,
                suffixed_commits: 0,
                nodes: 5_000,
                median_node_lines: Some(48.0),
                open_questions: 40,
                ..Measurement::default()
            };
            let f = compare(&profile, &m, &current());
            let finding = finding_for(&f, metric);
            assert_eq!(
                finding.verdict,
                Verdict::Divergent,
                "the case has to be divergent or it tests nothing: {finding:?}"
            );
            assert!(
                finding.measured.contains(side),
                "a divergent row must name the side it fell on, or it reads as inside the band \
                 it is reported outside of: {finding:?}"
            );
            // The question a person reads carries the same string, so the contradiction cannot
            // survive in the prose after being fixed in the table.
            assert!(
                finding
                    .question
                    .as_deref()
                    .is_some_and(|q| q.contains(side)),
                "{finding:?}"
            );
        }
    }

    /// Both halves of a row are in one unit — in the struct, and so in the JSON, since this is
    /// what `--format json` serializes. `declared 0.12–0.27  measured 12%` was two halves of
    /// one comparison in two different units.
    #[test]
    fn both_halves_of_a_row_are_in_the_same_unit() {
        let f = compare(&inquiry(), &allen_county(164), &current());
        for finding in f.iter().filter(|f| f.slot != "question_pressure") {
            assert!(
                finding.declared.ends_with('%'),
                "the band is a share: {finding:?}"
            );
            assert!(
                finding.measured.contains('%'),
                "and so is the value: {finding:?}"
            );
            let json = serde_json::to_value(finding).expect("a finding serializes");
            assert_eq!(json["declared"], finding.declared, "{json}");
            assert_eq!(json["measured"], finding.measured, "{json}");
        }
    }

    #[test]
    fn a_conforming_repository_produces_a_finding_for_every_band() {
        let f = compare(&inquiry(), &conformant(), &current());
        assert_eq!(f.len(), 2, "one finding per declared band: {f:?}");
        assert!(f.iter().all(|f| f.verdict == Verdict::Conforming), "{f:?}");
        assert!(
            f.iter().all(|f| f.question.is_none()),
            "a conforming metric asks nothing"
        );
    }

    /// Both ends of a band are inside it. The cluster is quoted as a range over six
    /// repositories, so a repository at an end is one of the six.
    #[test]
    fn the_ends_of_a_band_are_inside_it() {
        let band = Band {
            low: 0.13,
            high: 0.26,
        };
        assert!(band.holds(0.13));
        assert!(band.holds(0.26));
        assert!(!band.holds(0.12));
        assert!(!band.holds(0.27));
    }

    #[test]
    fn a_corpus_that_stopped_running_phases_is_asked_about_it() {
        let mut m = conformant();
        m.phase_commits = 0;
        let f = compare(&inquiry(), &m, &current());
        let phases = f.iter().find(|f| f.metric == "phase-commit-share").unwrap();
        assert_eq!(phases.verdict, Verdict::Divergent);
        assert!(phases.question.is_some(), "divergence asks a question");
    }

    /// #673: the divergence names the suffixed share rather than leaving 49% to be read as
    /// a vocabulary nobody is using.
    ///
    /// The count is asserted as a *subset*, not as a correction: the share the band is read
    /// against must be identical whether or not any of those commits wear a scope. A fix
    /// that lowered the number would be the suffix-stripping `split_scope` forbids.
    #[test]
    fn a_suffixed_share_is_named_without_moving_the_measurement() {
        let mut plain = conformant();
        plain.off_vocabulary_commits = 80;

        let mut suffixed = plain;
        suffixed.suffixed_commits = 73;

        let read = |m: &Measurement| {
            compare(&inquiry(), m, &current())
                .into_iter()
                .find(|f| f.metric == "off-vocabulary-share")
                .unwrap()
        };
        let (a, b) = (read(&plain), read(&suffixed));

        assert_eq!(a.measured, b.measured, "the measurement moved");
        assert_eq!(a.verdict, b.verdict, "the verdict moved");
        assert!(
            !a.question.unwrap().contains("73"),
            "counted a suffix nobody measured"
        );
        let q = b.question.unwrap();
        assert!(q.contains("73"), "does not name the suffixed count: {q}");
        assert!(q.contains("spelling to repair"), "{q}");
    }

    /// A conforming corpus is not handed a breakdown of a number it agrees with.
    #[test]
    fn a_conformant_corpus_is_told_nothing_about_suffixes() {
        let mut m = conformant();
        m.suffixed_commits = 5;
        let f = compare(&inquiry(), &m, &current());
        let v = f
            .iter()
            .find(|f| f.metric == "off-vocabulary-share")
            .unwrap();
        assert_eq!(v.verdict, Verdict::Conforming);
        assert!(v.question.is_none());
    }

    /// #674 asked which lines `median-node-lines` counted, and answered it in the rendered
    /// value. #692 asked whether the band belonged to the practice at all, and it did not —
    /// so the finding that carried the unit is retired and this reads no metric. What #674
    /// found was real: a band fitted on whole files was being read beside `node-too-long`,
    /// which reads prose. Retiring the band settles that by removing the comparison, and
    /// [`Measurement::median_node_lines`] is reported as a number nobody judges.
    #[test]
    fn the_retired_node_length_band_produces_no_finding() {
        let mut m = conformant();
        m.median_node_lines = Some(118.0);
        let f = compare(&inquiry(), &m, &current());
        assert!(
            !f.iter().any(|f| f.metric == "median-node-lines"),
            "the band is retired at revision 2 (#692): {f:?}"
        );
    }

    /// The base verb settles the phase, and the suffix is the only thing looked past.
    ///
    /// The negatives are the point: this is not a prefix match and not a general scope
    /// strip. `rephase(x)` and `phases` are different verbs, and a verb wearing something
    /// that is not a parenthesised suffix is read whole.
    #[test]
    fn a_scoped_phase_verb_still_settles_a_phase() {
        assert!(settles_a_phase("phase"));
        assert!(settles_a_phase("phase(section-nine)"));
        assert!(settles_a_phase("phase(per-district-trough)"));

        assert!(!settles_a_phase("phases"));
        assert!(!settles_a_phase("rephase(x)"));
        assert!(!settles_a_phase("(phase)"));
        assert!(!settles_a_phase("phase(unclosed"));
        assert!(!settles_a_phase(""));
    }

    /// The whole lesson of A0's retraction, as an assertion.
    #[test]
    fn a_prelude_with_no_phase_verb_is_vintage_and_never_divergence() {
        let mut m = conformant();
        m.phase_commits = 0;
        let old = Vintage {
            has_phase_verb: false,
            vocabulary_is_closed: false,
            graph_present: true,
        };
        let f = compare(&inquiry(), &m, &old);
        let phases = f.iter().find(|f| f.metric == "phase-commit-share").unwrap();
        assert_eq!(
            phases.verdict,
            Verdict::Vintage,
            "a repository that could not have run a phase has not stopped running them"
        );
        assert!(phases.question.is_none());
    }

    /// The second half of the same lesson: 43% "violations" against a vocabulary the
    /// vendored prelude never closed is a property of the template.
    #[test]
    fn an_open_vendored_vocabulary_makes_off_vocabulary_meaningless() {
        let mut m = conformant();
        m.off_vocabulary_commits = 43;
        let old = Vintage {
            has_phase_verb: false,
            vocabulary_is_closed: false,
            graph_present: true,
        };
        let f = compare(&inquiry(), &m, &old);
        let vocab = f
            .iter()
            .find(|f| f.metric == "off-vocabulary-share")
            .unwrap();
        assert_eq!(vocab.verdict, Verdict::Vintage);
    }

    /// The vintage exemption reaches exactly the two metrics an old prelude could not have
    /// produced, and it is a *reason* rather than a silence: both still report, as
    /// `Unmeasurable`, naming the vendored prelude.
    ///
    /// This used to assert the other half against `nodes-per-commit` — measurable at every
    /// vintage, so an old prelude bought no exemption from it. That band is retired (#692), and
    /// with both survivors gated the reachable statement is that the gate fires with its reason
    /// and never as a divergence.
    #[test]
    fn vintage_exempts_only_the_two_metrics_the_prelude_gates() {
        let mut m = conformant();
        m.phase_commits = 0;
        m.off_vocabulary_commits = m.commits;
        let old = Vintage {
            has_phase_verb: false,
            vocabulary_is_closed: false,
            graph_present: true,
        };
        let f = compare(&inquiry(), &m, &old);
        assert_eq!(f.len(), 2, "{f:?}");
        for gated in ["phase-commit-share", "off-vocabulary-share"] {
            let finding = f.iter().find(|f| f.metric == gated).unwrap();
            assert_eq!(
                finding.verdict,
                Verdict::Vintage,
                "a prelude that could not do this is not a corpus that stopped: {finding:?}"
            );
            assert!(
                finding.measured.contains("prelude"),
                "the exemption names its reason: {finding:?}"
            );
        }
    }

    #[test]
    fn an_empty_repository_is_unmeasurable_rather_than_divergent() {
        let f = compare(&inquiry(), &Measurement::default(), &current());
        assert!(
            f.iter().all(|f| f.verdict == Verdict::Unmeasurable),
            "{f:?}"
        );
    }

    /// A slot the profile leaves empty produces no finding. That is what distinguishes
    /// *this practice makes no claim here* from *this repository was not measured*.
    #[test]
    fn an_unpopulated_slot_is_not_reported() {
        let p = Profile::parse("kuten: minimal\nrevision: 1\n").unwrap();
        assert!(compare(&p, &conformant(), &current()).is_empty());
    }

    /// The empty slot every vendored revision carries parses; a populated one is refused
    /// rather than read by nothing (#1305).
    #[test]
    fn a_populated_policy_slot_is_refused_and_an_empty_one_parses() {
        for empty in [
            "policy:\n  proposes_overrides: []\n",
            "policy:\n",
            "policy: {}\n",
        ] {
            Profile::parse(&format!("kuten: x\nrevision: 1\n{empty}"))
                .unwrap_or_else(|e| panic!("{empty:?} is refused ({e})"));
        }
        let populated = "kuten: x\nrevision: 1\npolicy:\n  proposes_overrides:\n    \
                         - check: unrecognized-verb\n      severity: warn\n";
        let err = Profile::parse(populated).unwrap_err().to_string();
        assert!(err.contains("proposes 1 severity override"), "{err}");
        assert!(
            Profile::parse("kuten: x\nrevision: 1\npolicy:\n  severities: {x: off}\n").is_err(),
            "an unknown key under `policy` claims a severity and must not be dropped"
        );
    }

    #[test]
    fn the_phase_verb_is_read_as_a_table_row_and_not_as_the_word() {
        // Every vintage of GRAPH.md uses the word "phase" in prose. Only the vocabulary
        // table's own row says the verb exists.
        let prose = "A phase is a bounded unit of work. Phases settle onto the baseline.";
        assert!(!Vintage::read(prose).has_phase_verb);
        let table = "| Verb | When |\n| `phase` | A phase settled |\n";
        assert!(Vintage::read(table).has_phase_verb);
    }

    #[test]
    fn a_missing_vendored_graph_is_absent_rather_than_old() {
        let v = Vintage::absent();
        assert!(!v.graph_present);
        assert!(!v.has_phase_verb);
    }

    #[test]
    fn the_median_averages_the_two_middles_on_an_even_count() {
        assert_eq!(median(&[]), None);
        assert_eq!(median(&[40]), Some(40.0));
        assert_eq!(median(&[35, 45]), Some(40.0));
        assert_eq!(median(&[10, 35, 45]), Some(35.0));
    }

    #[test]
    fn a_declaration_carries_a_revision() {
        let d = Declaration::parse("kuten: inquiry\nrevision: 3\n").unwrap();
        assert_eq!(d.name, "inquiry");
        assert_eq!(d.revision, 3);
        // A record with no revision cannot be compared across one, so it does not parse.
        assert!(Declaration::parse("kuten: inquiry\n").is_err());
    }

    // ── the two kind-shaped slots ─────────────────────────────────────────────

    /// `authored` is the default, so a profile that names the slot without naming a
    /// direction is not thereby a projection.
    #[test]
    fn the_object_direction_defaults_to_authored() {
        let p = Profile::parse("kuten: x\nrevision: 1\nobject: {}\n").unwrap();
        assert_eq!(
            p.object.expect("the object slot").direction,
            Direction::Authored
        );
        let p = Profile::parse("kuten: x\nrevision: 1\nobject:\n  direction: projected\n").unwrap();
        assert_eq!(
            p.object.expect("the object slot").direction,
            Direction::Projected
        );
    }

    /// The object slot produces no finding: a direction is a declared state, not a
    /// measurement, and there is nothing in a repository to read it against.
    #[test]
    fn the_object_slot_declares_a_state_and_reports_no_divergence() {
        let p = Profile::parse("kuten: x\nrevision: 1\nobject:\n  direction: projected\n").unwrap();
        assert!(compare(&p, &conformant(), &current()).is_empty());
    }

    #[test]
    fn a_corpus_holding_open_questions_conforms_to_epistemic_pressure() {
        let f = compare(
            &inquiry_with_pressure("epistemic"),
            &conformant(),
            &current(),
        );
        assert_eq!(f.len(), 1, "one slot declared, one finding: {f:?}");
        assert_eq!(f[0].metric, "question-pressure");
        assert_eq!(f[0].verdict, Verdict::Conforming);
        assert_eq!(f[0].measured, "6 open");
        assert!(f[0].question.is_none(), "a conforming metric asks nothing");
    }

    /// The divergence RFC-0028 §5 names, and it is a question rather than a defect.
    #[test]
    fn a_corpus_that_has_opened_nothing_is_asked_about_it() {
        let mut m = conformant();
        m.open_questions = 0;
        let f = compare(&inquiry_with_pressure("epistemic"), &m, &current());
        assert_eq!(f[0].verdict, Verdict::Divergent);
        assert_eq!(f[0].measured, "none open");
        let q = f[0]
            .question
            .as_deref()
            .expect("divergence asks a question");
        assert!(q.contains("100 commits"), "{q}");
    }

    /// A repository with no history has not stopped asking; it has nothing to read.
    #[test]
    fn question_pressure_over_an_empty_history_is_unmeasurable() {
        let f = compare(
            &inquiry_with_pressure("epistemic"),
            &Measurement::default(),
            &current(),
        );
        assert_eq!(f[0].verdict, Verdict::Unmeasurable);
        assert!(f[0].question.is_none());
    }

    /// **G3.** The reserved kind parses, and it never diverges — whatever the repository
    /// shows. #578 is unscheduled, and a corpus must not be reported as failing a rule
    /// nothing has implemented.
    #[test]
    fn the_reserved_coverage_kind_parses_and_never_diverges() {
        let profile = inquiry_with_pressure("coverage");
        assert_eq!(
            profile.question_pressure.as_ref().expect("the slot").kind,
            PressureKind::Coverage
        );
        let shapes = [
            Measurement::default(),
            conformant(),
            Measurement {
                open_questions: 0,
                ..conformant()
            },
            Measurement {
                commits: 1,
                open_questions: 0,
                ..Measurement::default()
            },
        ];
        for m in shapes {
            let f = compare(&profile, &m, &current());
            assert_eq!(f.len(), 1, "{m:?}");
            assert_eq!(
                f[0].verdict,
                Verdict::Unmeasurable,
                "coverage is reserved and unimplemented; {m:?} must not read as divergence"
            );
            assert!(f[0].measured.contains("#578"), "{:?}", f[0]);
            assert!(f[0].question.is_none());
        }
    }

    /// Adding a kind-shaped finding must not have added a verdict. Four is the set every
    /// consumer — the JSON schema included — is written against.
    #[test]
    fn the_kind_shaped_finding_adds_no_verdict() {
        let mut seen = std::collections::BTreeSet::new();
        for kind in ["epistemic", "coverage"] {
            for m in [
                Measurement::default(),
                conformant(),
                Measurement {
                    open_questions: 0,
                    ..conformant()
                },
            ] {
                for f in compare(&inquiry_with_pressure(kind), &m, &current()) {
                    seen.insert(f.verdict.tag());
                }
            }
        }
        assert!(
            seen.is_subset(
                &["ok", "diverges", "vintage", "unmeasured"]
                    .into_iter()
                    .collect()
            ),
            "{seen:?}"
        );
    }

    #[test]
    fn every_pressure_kind_the_model_names_parses_under_its_own_name() {
        for kind in PressureKind::ALL {
            let p = Profile::parse(&format!(
                "kuten: x\nrevision: 1\nquestion_pressure:\n  kind: {}\n",
                kind.name()
            ))
            .unwrap_or_else(|e| panic!("`{}` does not parse ({e})", kind.name()));
            assert_eq!(p.question_pressure.expect("the slot").kind, *kind);
        }
    }

    /// Upstream adding a slot must not make a vendored profile unreadable in a binary that
    /// predates it.
    #[test]
    fn an_unknown_slot_parses() {
        let p = Profile::parse("kuten: inquiry\nrevision: 1\nsomething_new: {a: 1}\n").unwrap();
        assert_eq!(p.name, "inquiry");
    }

    // -- registers ------------------------------------------------------------------

    /// **G9's other half.** A repository that declares no object has one register, and every
    /// path is in it — including the ones that look most like an artifact.
    #[test]
    fn with_no_declaration_every_path_is_corpus() {
        let r = Registers::corpus_only();
        for p in [
            ".yidam/corpus/a.md",
            "web/index.html",
            "crates/x/src/lib.rs",
            "package.json",
            "README.md",
        ] {
            assert_eq!(r.register_of(p), Register::Corpus, "{p}");
        }
        assert!(!r.declares_object());
        assert_eq!(r.touch(&["web/index.html".into()]), Touch::CorpusOnly);
    }

    /// RFC-0062 §2.2: no declaration moves the corpus out of the corpus register, so
    /// `paths = ["**"]` cannot empty the reading. The glob keeps every other path.
    #[test]
    fn a_glob_over_the_corpus_leaves_the_corpus_in_the_corpus_register() {
        let r = Registers::of_globs(vec!["**".into()]);
        assert_eq!(r.register_of(".yidam/corpus/a.md"), Register::Corpus);
        assert_eq!(r.register_of("./.yidam/config.toml"), Register::Corpus);
        assert_eq!(r.register_of(".yidam"), Register::Corpus);
        assert_eq!(r.register_of(".yidamish/x"), Register::Object);
        assert_eq!(r.register_of("crates/a.rs"), Register::Object);
        assert_eq!(
            r.touch(&["crates/a.rs".into(), ".yidam/corpus/a.md".into()]),
            Touch::Both
        );
    }

    /// RFC-0062 §2.1 and §2.4: an object-only commit leaves every scoped count and lands in
    /// its `object_only_` twin, so scoped plus twin is the unscoped figure; a commit with no
    /// paths, as every merge arrives, and one touching both registers stay in scope.
    #[test]
    fn commit_measurement_reads_the_corpus_register_and_counts_what_it_left_out() {
        use crate::git::subjects::Subject;
        let s = |verb: &str, paths: &[&str]| Subject {
            hash: "x".into(),
            verb: verb.into(),
            text: format!("{verb}: x"),
            parents: 1,
            paths: paths.iter().map(|p| p.to_string()).collect(),
            body: String::new(),
        };
        let subjects = [
            s("phase", &[".yidam/corpus/a.md"]),
            s("revise", &[".yidam/corpus/b.md"]),
            s("Bump", &["crates/a.rs"]),
            s("phase(x)", &["crates/b.rs"]),
            s("tweak", &[]),
            s("Wire", &["crates/c.rs", ".yidam/corpus/c.md"]),
        ];
        let all: Vec<&Subject> = subjects.iter().collect();

        let whole = commit_measurement(&all, &Registers::corpus_only());
        assert_eq!(whole.commits, 6);
        assert_eq!(whole.object_only_commits, 0);

        let m = commit_measurement(&all, &Registers::of_globs(vec!["crates/**".into()]));
        assert_eq!(
            (
                m.commits,
                m.phase_commits,
                m.off_vocabulary_commits,
                m.suffixed_commits
            ),
            (4, 1, 2, 0)
        );
        assert_eq!(
            (
                m.object_only_commits,
                m.object_only_phase_commits,
                m.object_only_off_vocabulary_commits,
                m.object_only_suffixed_commits
            ),
            (2, 1, 2, 1)
        );
        assert_eq!(m.commits + m.object_only_commits, whole.commits);
        assert_eq!(
            m.off_vocabulary_commits + m.object_only_off_vocabulary_commits,
            whole.off_vocabulary_commits
        );
        assert_eq!(
            m.suffixed_commits + m.object_only_suffixed_commits,
            whole.suffixed_commits
        );
    }

    #[test]
    fn a_declared_glob_claims_what_it_names_and_everything_beneath_it() {
        let r = Registers::of_globs(vec![
            "web/**".into(),
            "crates".into(),
            "package.json".into(),
        ]);
        for p in [
            "web/index.html",
            "web/src/app/main.tsx",
            "crates/x/src/lib.rs",
            "package.json",
        ] {
            assert_eq!(r.register_of(p), Register::Object, "{p}");
        }
        for p in [".yidam/corpus/a.md", "README.md", "docs/web.md"] {
            assert_eq!(r.register_of(p), Register::Corpus, "{p}");
        }
    }

    #[test]
    fn a_star_stays_inside_one_segment_and_a_double_star_does_not() {
        let one = Registers::of_globs(vec!["src/*.rs".into()]);
        assert_eq!(one.register_of("src/main.rs"), Register::Object);
        assert_eq!(one.register_of("src/cmd/main.rs"), Register::Corpus);

        let many = Registers::of_globs(vec!["src/**/*.rs".into()]);
        assert_eq!(many.register_of("src/main.rs"), Register::Object);
        assert_eq!(many.register_of("src/cmd/lint/main.rs"), Register::Object);
        assert_eq!(many.register_of("src/main.py"), Register::Corpus);
    }

    #[test]
    fn every_touch_the_split_can_produce() {
        let r = Registers::of_globs(vec!["web/**".into()]);
        assert_eq!(r.touch(&["web/a.tsx".into()]), Touch::ObjectOnly);
        assert_eq!(r.touch(&[".yidam/corpus/a.md".into()]), Touch::CorpusOnly);
        assert_eq!(
            r.touch(&["web/a.tsx".into(), ".yidam/corpus/a.md".into()]),
            Touch::Both
        );
        assert_eq!(r.touch(&[]), Touch::None);
    }

    /// A blank or slash-suffixed entry is not a glob that claims the repository root.
    #[test]
    fn a_trailing_slash_and_an_empty_entry_are_normalised_away() {
        let r = Registers::of_globs(vec!["web/".into(), "  ".into(), "".into()]);
        assert!(r.declares_object());
        assert_eq!(r.register_of("web/a.tsx"), Register::Object);
        assert_eq!(r.register_of("README.md"), Register::Corpus);
    }

    /// #2078: a site that is artifact except one directory a run commits into, said in two
    /// globs instead of one glob per sibling of that directory.
    #[test]
    fn an_exception_gives_a_directory_back_to_the_corpus_in_any_order() {
        for globs in [
            vec!["web".to_string(), "!web/src/feeds/**".to_string()],
            vec!["! web/src/feeds/".to_string(), "web/**".to_string()],
        ] {
            let r = Registers::of_globs(globs);
            assert!(r.declares_object());
            for p in ["web/index.html", "web/src/app.tsx", "web/src/feedsx/a.json"] {
                assert_eq!(r.register_of(p), Register::Object, "{p}");
            }
            for p in [
                "web/src/feeds",
                "web/src/feeds/a.json",
                "web/src/feeds/x/b.xml",
            ] {
                assert_eq!(r.register_of(p), Register::Corpus, "{p}");
            }
        }
    }

    /// No re-inclusion beneath an exception: the `writes` refusal reads a literal prefix, and
    /// that is sound only if a prefix that is corpus has no object beneath it.
    #[test]
    fn an_exception_wins_over_a_narrower_claim_beneath_it() {
        let r = Registers::of_globs(vec![
            "!web/src/feeds".into(),
            "web/src/feeds/keep/**".into(),
        ]);
        assert_eq!(r.register_of("web/src/feeds/keep/a.json"), Register::Corpus);
    }

    /// Exceptions with nothing to except, and a bare `!`, declare no object.
    #[test]
    fn exceptions_alone_declare_no_object() {
        let r = Registers::of_globs(vec!["!web/src/feeds".into(), "!".into(), " ! ".into()]);
        assert!(!r.declares_object());
        assert_eq!(r.globs(), ["!web/src/feeds"]);
        assert_eq!(r.register_of("web/index.html"), Register::Corpus);
    }

    /// A repository with no `.yidam/config.toml` at all — which is every one of the six that
    /// defined this profile — gets one register.
    #[test]
    fn a_repository_with_no_config_declares_no_object() {
        let dir = tempfile::tempdir().expect("tempdir");
        assert!(!Registers::of_repo(dir.path()).declares_object());
    }

    #[test]
    fn the_paths_are_read_from_the_corpus_config() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(dir.path().join(".yidam")).expect("mkdir");
        std::fs::write(
            dir.path().join(".yidam/config.toml"),
            "[object]\npaths = [\"web/**\"]\n",
        )
        .expect("write");
        let r = Registers::of_repo(dir.path());
        assert!(r.declares_object());
        assert_eq!(r.register_of("web/a.tsx"), Register::Object);
    }
}

/// This file's keys, for the public roster: see `src/file_keys.rs`.
#[cfg(test)]
pub(crate) mod keys {
    use super::*;
    use crate::file_keys::File;
    use crate::tiers::Kind as Key;

    const FULL: &str = r#"
kuten: inquiry
revision: 3
"#;

    pub(crate) fn file() -> File {
        File::yaml::<Declaration>(Key::Kuten, ".yidam/decisions/kuten.yml", FULL)
            .unlisted("", &crate::file_keys::names_of::<Declaration>())
            .reader("Declaration::parse", |text| {
                drop(Declaration::parse(text).expect("it parses"))
            })
    }
}
