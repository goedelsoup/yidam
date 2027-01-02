//! What a check is, and how severe its findings are.
//!
//! A check reports; it does not decide what is acceptable. That decision belongs to the
//! baseline ([`super::baseline`]), and keeping the two apart is what lets a corpus carry
//! known debt without either silencing the check or wedging the gate shut.

pub use crate::severity::{Severity, LINT_SEVERITIES};

/// Which half of a node file a check's findings are located in.
///
/// The report's spans are *inferred*: `lint::json::span_for` has no location from the check,
/// so it finds the first line naming the thing the detail complains about. Over a whole file
/// that search cannot tell two identically-named things apart, and a node's `links:` block now
/// spells some of the same keys its body does — a link carrying `claim_tag:` (#857) made
/// `missing-property`'s "this instance does not carry `claim_tag`" point at a line that carries
/// it (#861).
///
/// So the check says which half it means. Nothing here is a guess about the finding's
/// *identity* — that is still the node — and a scope that matches nothing yields no span,
/// which is the documented and strictly better outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpanScope {
    /// Everything but the top-level `links:` block. The default, and right for every finding
    /// about what the node itself declares.
    Body,
    /// The top-level `links:` block alone. For the checks whose subject is an edge —
    /// `dangling-edge` quotes a target, and a target only ever appears there.
    Links,
    /// No line of the node file. For a finding about the node whose cause is written in
    /// other files: an `in` edge bound counts links other nodes author, and any line of the
    /// receiving file that names the relationship is one of its own links, not a cause
    /// (#2026). Set per finding with [`Violation::spanning`].
    Nowhere,
}

/// One replacement inside one line of one file: a piece of a finding's repair (#2539).
///
/// Bytes and a single line, because that is what every check that attaches one holds. `found`
/// is what the check read at the range. An applier compares it with the file before it writes,
/// so an edit computed over text that has since changed is skipped and never misplaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixEdit {
    /// Repo-relative path of the file, which is not always the finding's `node`: that may
    /// carry a `:line`.
    pub path: String,
    /// 1-based, as the report's `span.line` is.
    pub line: usize,
    /// Byte offsets into the line, 0-based, the end excluded.
    pub start: usize,
    pub end: usize,
    pub found: String,
    pub replacement: String,
}

impl FixEdit {
    /// `text` with this edit made, or `None` where the range no longer holds `found`.
    ///
    /// Every byte outside the range is kept, line endings included.
    pub fn made_in(&self, text: &str) -> Option<String> {
        let at = self.offset_in(text)?;
        let mut out = text.to_string();
        out.replace_range(at.clone(), &self.replacement);
        Some(out)
    }

    /// Where the range is in the whole of `text`, or `None` where it no longer holds `found`.
    pub fn offset_in(&self, text: &str) -> Option<std::ops::Range<usize>> {
        let mut lines = text.split_inclusive('\n');
        let before: usize = lines
            .by_ref()
            .take(self.line.checked_sub(1)?)
            .map(str::len)
            .sum();
        let line = lines.next()?;
        (line.get(self.start..self.end) == Some(self.found.as_str()))
            .then(|| before + self.start..before + self.end)
    }
}

/// One node failing one check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// Repo-relative path of the offending node. Half of the identity the baseline
    /// compares on — so it must be stable across runs and across machines.
    pub node: String,
    /// Prose describing this particular failure. Carried into the baseline so the file
    /// reads as a record, but never compared: rewording a message is not a corpus change.
    pub detail: String,
    /// How long this condition has held, for a check whose subject is corpus *state*.
    ///
    /// `None` for every other kind of finding, and the distinction is the one
    /// `prelude/GRAPH.md` draws about the commit checks: history cannot be rewritten to
    /// fix a verb, so a finding about an immutable event has no clock and gating on it
    /// could only ever be noise. An orphaned node can be linked or deleted today, so it
    /// has one.
    ///
    /// Which checks write this is not a detail of the checks — it is the whole population
    /// `[lint] escalate_after` can act on, and a consumer must be able to read it off a
    /// check that found nothing. [`Check::escalation_eligible`] is where it is declared.
    pub age: Option<super::history::Age>,
    /// This finding's severity, where the check's declared level cannot speak for all of
    /// them.
    ///
    /// `None` for almost every finding, and that is the point: a check meaning the same
    /// thing every time it fires says so once, in [`Check::severity`]. This is `Some`
    /// only where the *corpus* decides how much a finding matters, which is one
    /// invariant reported at two levels rather than two invariants. `unlicensed-edge` is
    /// the case it exists for: an undeclared relationship gates on a class that wrote
    /// `edge_policy: exhaustive` and reports on a class that said nothing, because the
    /// first contradicts a contract and the second contradicts an assumption.
    pub severity: Option<Severity>,
    /// Where in the node file this one finding's inferred span may land, where the check's
    /// [`Check::span_scope`] cannot speak for all of them.
    ///
    /// `None` for almost every finding, as with [`Self::severity`]. `edge-cardinality-exceeded`
    /// is the case it exists for: an `out` finding's cause is in the node's own `links:`
    /// block, and an `in` finding's is in other files.
    pub span_scope: Option<SpanScope>,
    /// The one correct repair, where the check knows it, as edits to make together (#2539).
    ///
    /// Empty for almost every finding. A check attaches a repair only when exactly one edit
    /// follows from the tree and it leaves what the corpus claims unchanged. A finding with
    /// two defensible repairs has none here, whatever its message suggests.
    /// [`super::fix::withhold`] then drops the ones in text this repository should not edit.
    pub fix: Vec<FixEdit>,
    /// What this finding is about, where [`Self::detail`] also says what the check measured.
    /// Read by [`Self::about`]. In no report.
    pub about: Option<String>,
    /// What [`Self::detail`] always says of that, where it is not how the words start. Read by
    /// [`Self::subject`]. In no report.
    pub phrase: Option<String>,
}

impl Violation {
    pub fn new(node: impl Into<String>, detail: impl Into<String>) -> Self {
        Self {
            node: node.into(),
            detail: detail.into(),
            age: None,
            severity: None,
            span_scope: None,
            fix: Vec::new(),
            about: None,
            phrase: None,
        }
    }

    /// Name what this finding is about, where its words also hold a measurement: the length of
    /// a file, or the line a passage moved to. An edit elsewhere changes those, and the finding
    /// is still the same one (#2966).
    pub fn concerning(mut self, about: impl Into<String>) -> Self {
        self.about = Some(about.into());
        self
    }

    /// What tells this finding from another of its check on its node: its words, or the part of
    /// them that is not a measurement.
    pub fn about(&self) -> &str {
        self.about.as_deref().unwrap_or(&self.detail)
    }

    /// Name the part of this finding's words that no measurement changes, where
    /// [`Self::concerning`] gives something the words do not start with.
    pub fn always_saying(mut self, phrase: impl Into<String>) -> Self {
        self.phrase = Some(phrase.into());
        self
    }

    /// How to know this finding in words that something recorded before its own changed.
    pub fn subject(&self) -> Subject {
        match &self.phrase {
            Some(phrase) => Subject::Holds(phrase.clone()),
            None => Subject::Starts(self.about().to_string()),
        }
    }

    /// Attach the repair. An empty list is no repair.
    pub fn fixed_by(mut self, fix: Vec<FixEdit>) -> Self {
        self.fix = fix;
        self
    }

    /// Declare where this one finding's span may land, overriding the check's.
    pub fn spanning(mut self, scope: SpanScope) -> Self {
        self.span_scope = Some(scope);
        self
    }

    /// Declare this one finding's severity, overriding the check's.
    ///
    /// Builder-shaped for the same reason [`Check::escalating_after`] is: the check
    /// functions stay pure, taking nodes and returning findings.
    pub fn at(mut self, severity: Severity) -> Self {
        self.severity = Some(severity);
        self
    }
}

/// How a finding is known in words that a baseline or a question recorded, where the end of its own
/// has changed since (#3468).
///
/// Neither record holds [`Violation::about`]. Each has the finding's words as they were, so those
/// are what this is held to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Subject {
    /// The words start with this, and then end or say where a node went.
    Starts(String),
    /// The words hold this.
    Holds(String),
}

impl Subject {
    /// Whether `words` are this finding's, whatever it measured when they were written.
    pub fn is_of(&self, words: &str) -> bool {
        let flat = crate::citation::flatten;
        let words = flat(words);
        match self {
            Self::Holds(phrase) => words.contains(&flat(phrase)),
            Self::Starts(about) => words
                .strip_prefix(&flat(about))
                .is_some_and(|end| end.is_empty() || end.starts_with(super::moves::NOW_AT)),
        }
    }
}

/// One thing a check could not decide on this machine, such as whether a quotation is in an
/// artifact whose bytes are not here (#3354).
///
/// Not a finding, and not the absence of one. A baseline entry about it is neither met nor
/// stale, so [`super::baseline::pair`] keeps it, and a question `propose` opened about it stands.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Undecided {
    /// The node, named as a finding of the check would name it.
    pub node: String,
    /// What the finding would say of its subject and of nothing measured, from the narrower
    /// phrase to the wider.
    pub says: [String; Self::PHRASES],
}

impl Undecided {
    /// How many phrases [`Self::says`] holds.
    pub const PHRASES: usize = 2;

    /// Whether `words`, a finding's as something recorded them, hold phrase `at` of
    /// [`Self::says`].
    pub fn is_about(&self, words: &str, at: usize) -> bool {
        words.contains(&self.says[at])
    }
}

/// What a check is before it has run: the four things its report says about it whether it
/// found anything or not.
///
/// **Declared once, beside the function that produces the check** (#1630). The roster lists
/// these, and the producer builds its [`Check`] from the same constant with [`Check::new`], so
/// the id a report carries and the id the roster declares are one value rather than two
/// spellings held together by a test. A `const` rather than a `static` so the roster can be a
/// `const` too; `&SPEC` is promoted to `'static` either way.
#[derive(Debug)]
pub struct CheckSpec {
    /// See [`Check::id`].
    pub id: &'static str,
    pub title: &'static str,
    /// The level the check declares. A producer may raise it from what the corpus says —
    /// `resolution-executor-unrecorded` does — but never by naming another spec.
    pub severity: Severity,
    /// See [`Check::rationale`].
    pub rationale: &'static str,
}

/// One invariant, its findings, and why anyone should care.
#[derive(Debug, Clone)]
pub struct Check {
    /// Stable identifier. The other half of the baseline's identity — renaming one
    /// invalidates every baseline entry that mentions it, so don't.
    pub id: &'static str,
    pub title: &'static str,
    pub severity: Severity,
    /// Why this check exists. Printed with `--explain`, because a check whose rationale
    /// lives only in a commit message gets deleted by the next person to trip it.
    pub rationale: &'static str,
    /// Whether `escalate_after` can reach this check's findings **at all**.
    ///
    /// Escalation needs two things at once, and [`Self::severity_of`] is where they meet: a
    /// threshold, and a finding carrying a clock. The first is a corpus's declaration; the
    /// second is a property of the check, and a check whose findings carry no age is
    /// unreachable by *every* value of `escalate_after`. Of the whole registry, exactly one
    /// check is eligible today.
    ///
    /// That went unstated, and it produced a wrong decision (#774): a derived corpus
    /// declined to arm `escalate_after` because the bulk of its findings were one
    /// malformed-tag shape awaiting an editorial pass — findings no threshold could ever
    /// have escalated. The prose describes the general shape of the mechanism and the reader
    /// had no way to discover the population it applies to. This field is that population,
    /// declared by the check that dates its own findings, carried on the wire as
    /// `checks[].escalation_eligible`, and held to what the checks actually do by
    /// `run_checks`'s tests.
    ///
    /// Declared rather than derived from `violations`, deliberately: a check that found
    /// nothing this run is still the kind of check that ages, and a consumer asking *would
    /// arming this reach me* must get the same answer on a clean corpus as on a dirty one.
    pub escalation_eligible: bool,
    /// Commits a dated finding may hold before it escalates to [`Severity::Error`].
    ///
    /// **Declared by the corpus, never hard-coded**, and `None` — no escalation ever — is
    /// the default. A number compiled into the binary would be one repository's judgement
    /// applied to every other, and a corpus that has just adopted this cannot argue with
    /// it. Set through `.yidam/config.toml`; see [`crate::config::LintConfig`].
    pub escalate_after: Option<usize>,
    /// Where in a node file this check's inferred spans may land, unless a finding says
    /// otherwise ([`Violation::span_scope`]). See [`SpanScope`].
    pub span_scope: SpanScope,
    pub violations: Vec<Violation>,
    /// What this run could not decide. In no report: the check that says why is another.
    pub undecided: Vec<Undecided>,
}

impl Check {
    /// This check's findings, under the id, title, severity and rationale its spec declares.
    pub fn new(spec: &'static CheckSpec, violations: Vec<Violation>) -> Self {
        Self {
            id: spec.id,
            title: spec.title,
            severity: spec.severity,
            rationale: spec.rationale,
            escalate_after: None,
            escalation_eligible: false,
            span_scope: SpanScope::Body,
            violations,
            undecided: Vec::new(),
        }
    }

    /// A check under an id no spec declares, for a test whose subject is the report's
    /// accounting rather than any one check.
    ///
    /// Test-only, so production code has exactly one way to name a check: its spec.
    #[cfg(test)]
    pub fn unregistered(
        id: &'static str,
        title: &'static str,
        severity: Severity,
        rationale: &'static str,
        violations: Vec<Violation>,
    ) -> Self {
        Self {
            id,
            title,
            severity,
            rationale,
            escalate_after: None,
            escalation_eligible: false,
            span_scope: SpanScope::Body,
            violations,
            undecided: Vec::new(),
        }
    }

    pub fn passed(&self) -> bool {
        self.violations.is_empty()
    }

    /// The severity of one finding: the check's, unless the finding or its residence time
    /// says otherwise.
    ///
    /// This is the function every consumer of severity must go through, and the reason the
    /// field is not enough on its own. `orphan-in` is Info because a node authored this
    /// morning legitimately has no inbound edges yet — a statement about a *young* finding
    /// that says nothing about one which has survived two hundred commits. Level alone
    /// cannot tell those apart; age can, and it is the discriminator that makes a
    /// corpus-state check gate-eligible at all.
    pub fn severity_of(&self, v: &Violation) -> Severity {
        match (self.escalate_after, &v.age) {
            (Some(n), Some(age)) if age.commits >= n => Severity::Error,
            // The finding's own level, then the check's. Escalation still wins over both:
            // it is a statement about a finding that has outlived every argument for
            // leniency, and nothing a check or a class declared up front outranks it.
            _ => v.severity.unwrap_or(self.severity),
        }
    }

    /// The highest severity any of this check's findings carries.
    ///
    /// What the text report heads the block with. A check whose base severity is Info and
    /// one of whose findings has escalated must not print `INFO` above a finding that
    /// fails the build.
    pub fn effective_severity(&self) -> Severity {
        self.violations
            .iter()
            .map(|v| self.severity_of(v))
            .min()
            .unwrap_or(self.severity)
    }

    /// Name what this run could not decide.
    pub fn leaving(mut self, undecided: Vec<Undecided>) -> Self {
        self.undecided = undecided;
        self
    }

    /// Declare the escalation threshold this corpus asked for.
    ///
    /// Builder-shaped so the check functions stay pure — they take nodes and return
    /// findings, and know nothing about a config file or a repository root.
    pub fn escalating_after(mut self, commits: Option<usize>) -> Self {
        self.escalate_after = commits;
        self
    }

    /// Declare that this check dates its findings, and is therefore escalation-eligible.
    ///
    /// **Said by the function that attaches the ages**, which is the only place the two can
    /// be kept honest: a check declaring this and never writing an `age` is a report that
    /// promises a gate it cannot raise, and one writing ages without declaring it escalates
    /// findings the contract said it could not. See [`Self::escalation_eligible`].
    pub fn dated(mut self) -> Self {
        self.escalation_eligible = true;
        self
    }

    /// Declare that this check's findings are about edges, so an inferred span must come from
    /// the `links:` block and from nowhere else.
    ///
    /// Builder-shaped like the two above, and for the same reason: the check functions take
    /// nodes and return findings. [`SpanScope::Body`] is the default because it is what almost
    /// every check means, and because the failure it prevents — a body finding anchored in the
    /// graph — is the one that misleads a reader about whether the finding is right at all.
    pub fn spanning_links(mut self) -> Self {
        self.span_scope = SpanScope::Links;
        self
    }

    /// Whether this finding gates. The single question the baseline and the diff ask.
    pub fn gates(&self, v: &Violation) -> bool {
        self.severity_of(v) == Severity::Error
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_check_with_no_violations_passes() {
        let c = Check::unregistered("x", "X", Severity::Error, "because", vec![]);
        assert!(c.passed());
    }

    fn aged(node: &str, commits: usize) -> Violation {
        Violation {
            node: node.into(),
            detail: "d".into(),
            severity: None,
            span_scope: None,
            fix: Vec::new(),
            about: None,
            phrase: None,
            age: Some(crate::cmd::lint::history::Age {
                sha: "abc".into(),
                ts: 1,
                commits,
            }),
        }
    }

    /// The default is that nothing escalates. A threshold compiled into the binary would
    /// be one corpus's judgement arriving as a build failure in every other.
    #[test]
    fn a_corpus_that_declares_no_threshold_escalates_nothing() {
        let c = Check::unregistered(
            "orphan-in",
            "T",
            Severity::Info,
            "r",
            vec![aged("n", 10_000)],
        );
        assert_eq!(c.severity_of(&c.violations[0]), Severity::Info);
        assert!(!c.gates(&c.violations[0]));
    }

    #[test]
    fn a_finding_at_the_threshold_escalates_and_a_younger_sibling_does_not() {
        let c = Check::unregistered(
            "orphan-in",
            "T",
            Severity::Info,
            "r",
            vec![aged("old", 100), aged("older", 101), aged("young", 99)],
        )
        .escalating_after(Some(100));

        assert_eq!(c.severity_of(&c.violations[0]), Severity::Error, "at N");
        assert_eq!(c.severity_of(&c.violations[1]), Severity::Error, "past N");
        assert_eq!(c.severity_of(&c.violations[2]), Severity::Info, "under N");
        // The block heads at the worst it contains, so INFO never sits above a failure.
        assert_eq!(c.effective_severity(), Severity::Error);
    }

    /// A finding with no clock cannot age. This is the commit checks' case: history cannot
    /// be rewritten to fix a verb, so there is nothing for a threshold to act on.
    #[test]
    fn a_finding_with_no_age_never_escalates() {
        let c = Check::unregistered(
            "x",
            "T",
            Severity::Warn,
            "r",
            vec![Violation::new("n", "d")],
        )
        .escalating_after(Some(1));
        assert_eq!(c.severity_of(&c.violations[0]), Severity::Warn);
    }

    /// Escalation only ever raises. A threshold must not quietly downgrade an Error check
    /// whose findings happen to be young.
    #[test]
    fn a_young_finding_on_an_error_check_still_gates() {
        let c = Check::unregistered(
            "dangling-edge",
            "T",
            Severity::Error,
            "r",
            vec![aged("n", 1)],
        )
        .escalating_after(Some(100));
        assert_eq!(c.severity_of(&c.violations[0]), Severity::Error);
        assert!(c.gates(&c.violations[0]));
    }
}
