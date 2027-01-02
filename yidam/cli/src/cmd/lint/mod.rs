//! `yidam lint` — run every check, compare against the ratchet, report.
//!
//! The gate answers one question: *did this commit make the corpus less clean?* It does
//! not answer *is the corpus clean?*, which for any repository with history is usually no.
//! Conflating the two is what produces a gate that is either permanently red or
//! permanently ignored; see [`baseline`].

mod annotated;
pub(crate) mod args;
pub(crate) mod articles;
pub(crate) mod asks;
pub(crate) mod attest;
pub(crate) mod baseline;
pub(crate) mod calculators;
pub(crate) mod checks;
pub(crate) mod citations;
pub(crate) mod commitments;
pub(crate) mod commits;
pub(crate) mod deliberation;
pub(crate) mod edge_claims;
pub(crate) mod elector_receipt;
pub(crate) mod fix;
pub(crate) mod goals;
pub(crate) mod history;
pub(crate) mod independence;
pub(crate) mod input;
pub mod json;
pub(crate) mod line_citations;
pub(crate) mod lineage;
pub(crate) mod local_citations;
pub(crate) mod model;
pub(crate) mod moves;
pub(crate) mod not_read;
pub(crate) mod pins;
pub(crate) mod prose_commits;
pub(crate) mod questions;
pub(crate) mod quotations;
#[cfg(test)]
mod records_are_not_prose;
pub(crate) mod refusals;
pub(crate) mod resolve;
pub(crate) mod scope;
pub(crate) mod skills;
pub(crate) mod supersedes;
pub(crate) mod symbols;
pub(crate) mod tables;
#[cfg(test)]
mod testkit;
pub(crate) mod ttl;
pub(crate) mod uncited;
pub(crate) mod unread;

use std::collections::HashSet;
use std::path::Path;

use anyhow::Result;

use model::CheckSpec;
pub use model::{Check, Severity, Violation, LINT_SEVERITIES};

/// The wire report, built exactly as `--format json` builds it.
///
/// Exposed for `serve --lsp`, which needs the same debt accounting the gate uses: a finding
/// the baseline already records is inherited and must not be rendered as a regression.
pub(crate) fn build_report(root: &Path, checks: &[Check]) -> Result<json::LintReport> {
    let g = baseline::gate(root, checks)?;
    Ok(json::build(root, checks, &g.baseline, &g.diff))
}

/// The errors and warnings about the file at `rel` that the baseline does not hold, one line
/// each, for `yidam hook lint-edit`.
pub(crate) fn findings_about(root: &Path, rel: &str) -> Result<Vec<String>> {
    crate::paths::require_yidam_repo(root)?;
    refuse_unloadable(root, &crate::config::Config::at(root))?;
    let report = build_report(root, &run_checks(root, &Options::default()))?;
    let mut out = Vec::new();
    for check in &report.checks {
        for v in &check.violations {
            if file_of(&v.node) == rel && !v.in_baseline && v.severity != Severity::Info.as_str() {
                let line = v.span.map(|s| format!(":{}", s.line)).unwrap_or_default();
                out.push(format!(
                    "{} [{}] {rel}{line}: {}",
                    v.severity, check.id, v.detail
                ));
            }
        }
    }
    Ok(out)
}

/// The severity `unrecognized-verb` reports at.
///
/// Exposed so that a surface rendering the same rule somewhere else — `yidam vocabulary
/// --check`, and through it the SCM input box — reads its severity from the check rather
/// than restating it. A squiggle stricter than the gate is an editor asserting a verdict
/// nobody agreed to.
pub(crate) fn commit_verb_severity() -> Severity {
    commits::unrecognized_verb(&[], &crate::kuten::Registers::corpus_only()).severity
}

/// The spec of the check `id` names.
pub(crate) fn spec(id: &str) -> Option<&'static CheckSpec> {
    ROSTER.iter().map(|e| e.spec).find(|s| s.id == id)
}

use crate::corpus::Overlay;
use crate::report::GateFailed;

/// How `lint` was invoked.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// Report everything, gate on nothing. Escape hatch, not a mode of operation.
    pub warn_only: bool,
    /// Print each check's rationale alongside its findings.
    pub explain: bool,
    /// Also check the git log against the commit vocabulary.
    pub commits: bool,
    /// Restrict the commit check to a revision range (e.g. `main..HEAD`).
    pub range: Option<String>,
    /// Rewrite the baseline from this run instead of gating on it.
    pub bless: bool,
    /// Write a baseline only if there is not one already, then exit.
    ///
    /// The adoption path, and safe to run unconditionally — which is the whole point, so
    /// that re-vendoring can call it without first asking whether this repository has ever
    /// blessed anything. A repository that has never created a baseline is the case this
    /// exists for, not the exception: the measured corpus with a third of its nodes
    /// unreachable had no `lint-baseline.yml` at all, so a ratchet had nothing to ratchet
    /// against and reported clean.
    pub init_baseline: bool,
    /// Make the repairs the checks attach, then report what is left (#2539).
    pub fix: bool,
    /// With [`Self::fix`]: print the edits as a diff and write nothing.
    pub dry_run: bool,
    /// Merge both sides of a baseline in conflict, then gate on the result (#2607).
    pub resolve: bool,
    /// Output format. `text` is what this command has always printed.
    pub format: crate::annotate::GateFormat,
    /// The catalog's commit history, shared with whoever else in this run dates the catalog.
    /// A clone shares it. `Default` is a handle nobody else holds.
    pub history: std::sync::Arc<ttl::History>,
}

/// Run every check against the repository at `root`.
pub fn run_checks(root: &Path, opts: &Options) -> Vec<Check> {
    run_checks_with(root, opts, &Overlay::default())
}

/// Every check, reading through `overlay` rather than straight from disk.
pub fn run_checks_with(root: &Path, opts: &Options, overlay: &Overlay) -> Vec<Check> {
    run_entries(root, opts, overlay, |_| true)
}

/// The checks this run asks that `wanted` also picks by id. `lint --fix` runs the few that
/// attach a repair, once per round, without paying for the whole roster each time.
fn run_entries(
    root: &Path,
    opts: &Options,
    overlay: &Overlay,
    wanted: fn(&str) -> bool,
) -> Vec<Check> {
    // One read of the corpus for the whole run (#925). Nodes, classes, sources and the
    // resolved graph come from here and are loaded at most once each, where this function
    // used to run three walks and three loaders of its own and every edge-reading check
    // re-derived the graph from the node list it was handed.
    //
    // The overlay is cloned in rather than passed per loader: the buffers the language
    // server holds are a property of *this corpus*, and the unsaved-instance step that used
    // to be written out here is now [`crate::corpus::Corpus::instance_paths`]'s, which is
    // why no surface reading a corpus can forget it again.
    let corpus = crate::corpus::Corpus::open_with(root, overlay.clone());
    // Degrades to the built-ins rather than failing: an editor mid-edit must keep getting
    // answers out of a manifest with a typo in it. `lint` proper reads it through
    // `Authorship::load` first, where there is an error channel to report the typo on.
    let authorship = crate::authorship::Authorship::load_or_default(root);
    let input = input::Input::new(root, opts, overlay, &corpus, &authorship);

    let mut all: Vec<Check> = ROSTER
        .iter()
        .filter(|e| e.asked.of(opts) && wanted(e.spec.id))
        .map(|e| (e.run)(&input))
        .collect();

    // The corpus's threshold, handed to every check rather than to the one that dates.
    //
    // That reads like over-reach and is the opposite. [`Check::severity_of`] escalates only a
    // finding carrying an age, so a threshold on a check that dates nothing is inert — the
    // two forms are behaviourally identical, and this one has no second half to forget. The
    // call site used to read `orphan_in_dated(…).escalating_after(escalate_after)`, which made
    // opting in a separate act from dating: a check that grew a clock and not that suffix
    // would have reported itself escalation-eligible and escalated nothing, which is #774's
    // defect with the halves swapped. Eligibility is now declared once, by `Check::dated`, at
    // the point the ages are attached.
    let escalate_after = input.escalate_after();
    for check in &mut all {
        check.escalate_after = escalate_after;
    }

    suppress_unparsed(&mut all, &corpus, input.universal());
    // Replay committed history only after releasing the working graph and its views.
    drop(input);
    drop(corpus);
    if let Some(check) = all.iter_mut().find(|c| c.id == checks::ORPHAN_IN.id) {
        date_orphans(root, check);
    }
    attribute_projected(&mut all, root);
    fix::withhold(&mut all, root, &authorship, overlay);
    all
}

/// In a projection, every finding under the corpus names who wrote it (RFC-0064 §4).
///
/// On `detail`, which the baseline carries and never compares, so attributing a finding does
/// not make it a new one. The severity is not touched: a projection's defect is still a defect.
fn attribute_projected(all: &mut [Check], root: &Path) {
    let Some(by) = crate::projection::producer(root) else {
        return;
    };
    let note = crate::projection::attribution(&by);
    for v in all.iter_mut().flat_map(|c| c.violations.iter_mut()) {
        if crate::projection::under_corpus(&v.node) {
            v.detail = format!("{} — {note}", v.detail);
        }
    }
}

/// The roster's ids that `reported` does not carry: every check this run left unasked.
///
/// What the baseline accounting needs in order to carry an entry rather than resolve it
/// (#1114). Derived from the report rather than from [`Options`] because the report is what
/// the run actually asked — [`run_checks_with`] filters by [`Asked`], and every check that runs
/// reports, passing or not — and because two callers (`serve --lsp`, `cycle`) hold a report
/// and no options. An id the roster does not hold is never on this list, which is what keeps
/// a retired check's entries stale.
pub(crate) fn unasked(reported: &[Check]) -> Vec<&'static str> {
    ROSTER
        .iter()
        .map(|e| e.spec.id)
        .filter(|id| !reported.iter().any(|c| c.id == *id))
        .collect()
}

/// Whether a check runs on every invocation, or only when asked for.
///
/// Modelled on `doctor`'s [`Asked`](crate::cmd::doctor), and deliberately *not* the same
/// answer: doctor reports an unaskable question as `skipped`, because its report is a list of
/// verdicts about one repository and a question that vanished cannot be told from one that was
/// never wired in. A lint check is the other shape — its findings are compared against a
/// baseline keyed by check id, and a check reporting zero findings because nobody asked for it
/// would claim the corpus passed a question nobody put to it. So the entry is left out of the
/// report entirely, which is what `--commits` has always done.
///
/// Absence alone did not settle the baseline (#1114): the accounting used to seed itself from
/// every entry the file carried whichever checks ran, so a corpus that baselined a finding
/// from a conditional check failed as a *stale* baseline under the invocation that could not
/// decide it. The gate now hears which ids went unasked — [`unasked`], derived from the report
/// — and carries their entries rather than resolving them; a blessing carries them the same
/// way. Pinned by `baseline::tests::an_unasked_check_carries_its_entries` and
/// `a_baseline_written_by_one_build_survives_the_other`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    /// Every run.
    Always,
    /// Only under `--commits`.
    ///
    /// The one check whose subject is not the corpus but the history that produced it. It is
    /// opt-in because reading the log is not free and because a repository being linted
    /// mid-rebase has a log that is nobody's statement about anything.
    WithCommits,
    /// Only where this build has a typechecker for the typed calculator arm (#1099).
    ///
    /// Not an option the caller passes but a property of the binary: `calculators-gluon` is
    /// a feature, so a binary built without it (a release before #2834 is one) has no VM to
    /// typecheck a `.glu` with. The two checks behind this — `calculator-scope` and
    /// `calculator-type` — are then **absent from the report** rather than reported empty: a
    /// check that ran and found nothing says the corpus was held to the closed prelude, and a
    /// binary with no typechecker did not hold it to anything. Reporting that as a pass is the
    /// one reading of the report nobody could correct from the report.
    ///
    /// Either binary can gate a corpus the other blessed: a baseline entry for one of these two
    /// is carried, not resolved, in a build without the feature (#1114, [`unasked`]). What the
    /// light build cannot do is *decide* the entry, and its report says so.
    ///
    /// What both binaries do decide is `calculator-script`, which is [`Self::Always`]: the macro
    /// refusal is text. See [`calculators`] for why the split falls exactly there.
    WithTypechecker,
}

impl Asked {
    fn of(self, opts: &Options) -> bool {
        match self {
            Self::Always => true,
            Self::WithCommits => opts.commits,
            Self::WithTypechecker => cfg!(feature = "calculators-gluon"),
        }
    }
}

/// One check: what it is, when it runs, and what produces it.
struct Entry {
    /// The spec the producer builds its check from — the same constant, not a second spelling
    /// of its id (#1630). It is what makes the report's contents readable without running it:
    /// [`unasked`] reads the ids off it. A group producer's entry takes the field of its
    /// `Checks` named for this spec, and
    /// [`tests::every_entry_produces_the_check_its_spec_declares`] runs every entry, asked or
    /// not, to hold the two together.
    spec: &'static CheckSpec,
    asked: Asked,
    run: fn(&input::Input) -> Check,
}

/// Every check `lint` runs, in the order the report carries them.
///
/// **One list, and it is this one.** It replaced a four-hundred-line function that
/// interleaved sixty heterogeneous calls with the readings they needed (#928); the readings
/// are [`input::Input`]'s now, and each entry below is one expression. `doctor`'s `ROSTER` is
/// the same shape for the same reason, and the two should stay recognisable as each other.
///
/// ## Why a hand-written list is not the hole it looks like (#680)
///
/// A `pub fn … -> Check` added to `checks/` and not added here would compile, pass its own
/// unit tests, and never run — and the corpus would report clean.
///
/// It cannot. `mod cmd;` is private (`lib.rs:3`), `lint` and `checks` are `pub(crate)`, and
/// nothing re-exports them — so a check function no registry calls is unreachable from
/// outside the crate, and `dead_code` is an **error** under `ci-cli`'s `-D warnings`. Its own
/// unit test does not save it: the `lib` target is built without `cfg(test)`.
///
/// That guarantee is a property of the privacy, not of this file, and nothing stated it until
/// `tests/gates/lint_registry.rs` — which asserts each link of that chain, because the day someone
/// writes `pub use cmd::lint;` the hole opens with nothing going red.
const ROSTER: &[Entry] = &[
    // First, because it is the finding that says whether the rest of the report is about the
    // corpus or about what serde made of a file it could not read.
    Entry {
        spec: &checks::MALFORMED_YAML,
        asked: Asked::Always,
        run: |i| {
            checks::malformed_yaml(
                i.nodes(),
                i.classes(),
                i.sources(),
                i.decisions(),
                i.universal(),
            )
        },
    },
    // Second, and beside it for the same reason: the block it reports is YAML the file parses,
    // so `malformed-yaml` cannot see it and the two together are "what did not read".
    Entry {
        spec: &checks::FINDINGS_MALFORMED,
        asked: Asked::Always,
        run: |i| checks::findings_malformed(i.nodes(), i.classes(), i.sources(), i.decisions()),
    },
    // Third, for what did not read at all: every check below is about the files a walk returned.
    Entry {
        spec: &not_read::FILE_NOT_READ,
        asked: Asked::Always,
        run: not_read::file_not_read,
    },
    Entry {
        spec: &checks::MISSING_CLASS,
        asked: Asked::Always,
        run: |i| checks::missing_class(i.nodes()),
    },
    Entry {
        spec: &checks::UNKNOWN_CLASS,
        asked: Asked::Always,
        run: |i| checks::unknown_class(i.nodes(), i.defined()),
    },
    Entry {
        spec: &checks::CLASS_DIRECTORY_MISMATCH,
        asked: Asked::Always,
        run: |i| checks::class_directory_mismatch(i.nodes(), i.defined()),
    },
    Entry {
        spec: &checks::ORPHAN_OUT,
        asked: Asked::Always,
        run: |i| checks::orphan_out(i.nodes(), i.classes()),
    },
    Entry {
        spec: &checks::DANGLING_EDGE,
        asked: Asked::Always,
        run: |i| checks::dangling_edge(i.nodes(), i.edges(), i.moves()),
    },
    Entry {
        spec: &checks::EDGE_LEAVES_THE_CORPUS,
        asked: Asked::Always,
        run: |i| checks::edge_leaves_the_corpus(i.nodes(), i.edges(), &i.link_bounds()),
    },
    Entry {
        spec: &checks::UNDECLARED_PROPERTY,
        asked: Asked::Always,
        run: |i| checks::undeclared_property(i.nodes(), i.classes(), i.universal()),
    },
    Entry {
        spec: &checks::MISSING_PROPERTY,
        asked: Asked::Always,
        run: |i| checks::missing_property(i.nodes(), i.classes()),
    },
    Entry {
        spec: &checks::NODE_TOO_LONG,
        asked: Asked::Always,
        run: |i| checks::node_too_long(i.nodes(), i.classes(), i.prose_fields()),
    },
    Entry {
        spec: &checks::NODE_TOO_MANY_PASSAGES,
        asked: Asked::Always,
        run: |i| {
            checks::node_too_many_passages(
                i.nodes(),
                i.classes(),
                i.prose_fields(),
                i.retrievable(),
            )
        },
    },
    Entry {
        spec: &checks::PROPERTY_TYPE,
        asked: Asked::Always,
        run: |i| checks::property_type(i.nodes(), i.classes(), i.universal()),
    },
    Entry {
        spec: &checks::LIST_DECLARATION_INVALID,
        asked: Asked::Always,
        run: |i| checks::list_declaration_invalid(i.classes()),
    },
    Entry {
        spec: &checks::PROPERTY_TYPE_UNKNOWN,
        asked: Asked::Always,
        run: |i| checks::property_type_unknown(i.classes()),
    },
    Entry {
        spec: &checks::METRIC_DECLARATION_INVALID,
        asked: Asked::Always,
        run: |i| checks::metric_declaration_invalid(i.classes()),
    },
    Entry {
        spec: &checks::ALIAS_DECLARATION_INVALID,
        asked: Asked::Always,
        run: |i| checks::alias_declaration_invalid(i.nodes(), i.classes()),
    },
    Entry {
        spec: &checks::ALIAS_COLLIDES,
        asked: Asked::Always,
        run: |i| checks::alias_collides(i.nodes(), i.classes()),
    },
    Entry {
        spec: &checks::METRIC_SUMS_A_RATIO,
        asked: Asked::Always,
        run: |i| checks::metric_sums_a_ratio(i.classes()),
    },
    Entry {
        spec: &checks::EDGE_CARDINALITY_INVALID,
        asked: Asked::Always,
        run: |i| checks::edge_cardinality_invalid(i.classes()),
    },
    Entry {
        spec: &checks::EDGE_QUALIFIER_INVALID,
        asked: Asked::Always,
        run: |i| checks::edge_qualifier_invalid(i.classes()),
    },
    Entry {
        spec: &checks::EDGE_TARGET_NOT_A_STRING,
        asked: Asked::Always,
        run: |i| checks::edge_target_not_a_string(i.classes()),
    },
    Entry {
        spec: &checks::EDGE_TARGET_UNKNOWN_CLASS,
        asked: Asked::Always,
        run: |i| checks::edge_target_unknown_class(i.classes(), i.defined()),
    },
    Entry {
        spec: &checks::UNIMPLEMENTED_CLASS,
        asked: Asked::Always,
        run: |i| checks::unimplemented_class(i.classes(), i.types()),
    },
    Entry {
        spec: &checks::UNLICENSED_EDGE,
        asked: Asked::Always,
        run: |i| checks::unlicensed_edge(i.nodes(), i.edges(), i.classes()),
    },
    Entry {
        spec: &checks::EDGE_KEY_UNDECLARED,
        asked: Asked::Always,
        run: |i| checks::edge_key_undeclared(i.nodes(), i.edges(), i.classes()),
    },
    Entry {
        spec: &checks::EDGE_QUALIFIER_VALUE,
        asked: Asked::Always,
        run: |i| checks::edge_qualifier_value(i.nodes(), i.edges(), i.classes()),
    },
    Entry {
        spec: &checks::EDGE_TARGET_CLASS,
        asked: Asked::Always,
        run: |i| checks::edge_target_class(i.nodes(), i.edges(), i.classes()),
    },
    Entry {
        spec: &checks::EDGE_CARDINALITY_EXCEEDED,
        asked: Asked::Always,
        run: |i| checks::edge_cardinality_exceeded(i.nodes(), i.edges(), i.classes()),
    },
    Entry {
        spec: &checks::EDGE_CARDINALITY_UNMET,
        asked: Asked::Always,
        run: |i| checks::edge_cardinality_unmet(i.nodes(), i.edges(), i.classes()),
    },
    Entry {
        spec: &checks::EDGE_CYCLE,
        asked: Asked::Always,
        run: |i| checks::edge_cycle(i.nodes(), i.edges(), i.classes()),
    },
    Entry {
        spec: &checks::INTERVAL_OVERLAP,
        asked: Asked::Always,
        run: |i| checks::interval_overlap(i.nodes(), i.edges(), i.classes()),
    },
    Entry {
        spec: &checks::INTERVAL_GAP,
        asked: Asked::Always,
        run: |i| checks::interval_gap(i.nodes(), i.edges(), i.classes()),
    },
    Entry {
        spec: &edge_claims::UNTAGGED,
        asked: Asked::Always,
        run: |i| i.edge_claim_checks().untagged.clone(),
    },
    Entry {
        spec: &edge_claims::VERIFIED_UNSOURCED,
        asked: Asked::Always,
        run: |i| i.edge_claim_checks().verified_unsourced.clone(),
    },
    Entry {
        spec: &edge_claims::STANDING_UNHELD,
        asked: Asked::Always,
        run: |i| i.edge_claim_checks().standing_unheld.clone(),
    },
    Entry {
        spec: &edge_claims::SOURCE_UNRESOLVED,
        asked: Asked::Always,
        run: |i| i.edge_claim_checks().source_unresolved.clone(),
    },
    Entry {
        spec: &edge_claims::ENTRY_SOURCE_UNRESOLVED,
        asked: Asked::Always,
        run: |i| {
            edge_claims::entry_source_unresolved(
                i.nodes(),
                i.claim_fields(),
                i.sources(),
                i.decisions(),
                i.catalog_dir(),
            )
        },
    },
    Entry {
        spec: &edge_claims::SOURCE_DECISION_SUPERSEDED,
        asked: Asked::Always,
        run: |i| i.edge_claim_checks().source_decision_superseded.clone(),
    },
    Entry {
        spec: &citations::UNRESOLVED,
        asked: Asked::Always,
        run: |i| i.citation_checks().unresolved.clone(),
    },
    Entry {
        spec: &citations::SPAN_DRIFT,
        asked: Asked::Always,
        run: |i| i.citation_checks().span_drift.clone(),
    },
    Entry {
        spec: &citations::PIN_MOVED,
        asked: Asked::Always,
        run: |i| i.citation_checks().pin_moved.clone(),
    },
    Entry {
        spec: &citations::UNPINNED,
        asked: Asked::Always,
        run: |i| i.citation_checks().unpinned.clone(),
    },
    Entry {
        spec: &local_citations::UNRESOLVED,
        asked: Asked::Always,
        run: |i| i.local_citation_checks().unresolved.clone(),
    },
    Entry {
        spec: &local_citations::SPAN_DRIFT,
        asked: Asked::Always,
        run: |i| i.local_citation_checks().span_drift.clone(),
    },
    Entry {
        spec: &local_citations::TAG_DRIFT,
        asked: Asked::Always,
        run: |i| i.local_citation_checks().tag_drift.clone(),
    },
    Entry {
        spec: &local_citations::UNTAGGED,
        asked: Asked::Always,
        run: |i| i.local_citation_checks().untagged.clone(),
    },
    Entry {
        spec: &asks::UNRESOLVED,
        asked: Asked::Always,
        run: |i| i.ask_checks().unresolved.clone(),
    },
    Entry {
        spec: &asks::MALFORMED,
        asked: Asked::Always,
        run: |i| i.ask_checks().malformed.clone(),
    },
    Entry {
        spec: &quotations::UNRESOLVED,
        asked: Asked::Always,
        run: |i| i.quotation_checks().unresolved.clone(),
    },
    Entry {
        spec: &quotations::SPAN_DRIFT,
        asked: Asked::Always,
        run: |i| i.quotation_checks().span_drift.clone(),
    },
    Entry {
        spec: &quotations::UNCHECKED,
        asked: Asked::Always,
        run: |i| i.quotation_checks().unchecked.clone(),
    },
    Entry {
        spec: &refusals::SPAN_DRIFT,
        asked: Asked::Always,
        run: |i| refusals::refusal_span_drift(i.nodes()),
    },
    Entry {
        spec: &refusals::UNDECLARED,
        asked: Asked::Always,
        run: |i| refusals::refusal_undeclared(i.nodes(), i.universal()),
    },
    Entry {
        spec: &checks::VERIFIED_UNSOURCED,
        asked: Asked::Always,
        run: |i| {
            checks::verified_unsourced(
                i.nodes(),
                i.sources(),
                i.claim_fields(),
                i.decisions(),
                i.catalog_dir(),
                &i.quotations(),
            )
        },
    },
    Entry {
        spec: &checks::CATALOG_EXPIRED,
        asked: Asked::Always,
        run: |i| checks::catalog_expired(i.catalog_ages(), i.sources(), i.cites()),
    },
    Entry {
        spec: &checks::CATALOG_UNOBTAINED_BUT_CITED,
        asked: Asked::Always,
        run: |i| checks::catalog_unobtained_but_cited(i.sources(), i.cites()),
    },
    Entry {
        spec: &checks::NAME_NOT_A_SLUG,
        asked: Asked::Always,
        run: |i| checks::name_not_a_slug(i.nodes(), i.classes()),
    },
    Entry {
        spec: &checks::REFERENCE_NOT_IN_THE_GRAMMAR,
        asked: Asked::Always,
        run: |i| checks::reference_not_in_the_grammar(i.nodes()),
    },
    Entry {
        spec: &checks::REFERENCE_UNRESOLVED,
        asked: Asked::Always,
        run: |i| checks::reference_unresolved(i.nodes(), i.moves()),
    },
    Entry {
        spec: &checks::MISSING_LABEL,
        asked: Asked::Always,
        run: |i| checks::missing_label(i.nodes()),
    },
    Entry {
        spec: &checks::LABEL_SHARED,
        asked: Asked::Always,
        run: |i| checks::label_shared(i.nodes(), i.edges(), i.classes()),
    },
    Entry {
        spec: &checks::MISSING_DESCRIPTION,
        asked: Asked::Always,
        run: |i| checks::missing_description(i.nodes(), i.prose_fields()),
    },
    Entry {
        spec: &checks::CLAIM_TAG_MALFORMED,
        asked: Asked::Always,
        run: |i| checks::claim_tag_malformed(i.tag_prose()),
    },
    Entry {
        spec: &checks::CATALOG_USED_BY_DECLARED,
        asked: Asked::Always,
        run: |i| checks::catalog_used_by_declared(i.sources()),
    },
    Entry {
        spec: &checks::CATALOG_LOCATION_MALFORMED,
        asked: Asked::Always,
        run: |i| checks::catalog_location_malformed(i.sources(), i.packs()),
    },
    Entry {
        spec: &pins::UNRESOLVED,
        asked: Asked::Always,
        run: |i| i.pin_checks().unresolved.clone(),
    },
    Entry {
        spec: &pins::AMBIGUOUS,
        asked: Asked::Always,
        run: |i| i.pin_checks().ambiguous.clone(),
    },
    Entry {
        spec: &pins::ABBREVIATED,
        asked: Asked::Always,
        run: |i| i.pin_checks().abbreviated.clone(),
    },
    Entry {
        spec: &pins::SYMBOL_MISSING,
        asked: Asked::Always,
        run: |i| i.pin_checks().symbol_missing.clone(),
    },
    Entry {
        spec: &pins::UNCHECKED,
        asked: Asked::Always,
        run: |i| i.pin_checks().unchecked.clone(),
    },
    Entry {
        spec: &tables::DECLARATION_INVALID,
        asked: Asked::Always,
        run: |i| i.table_checks().declaration_invalid.clone(),
    },
    Entry {
        spec: &tables::SHAPE,
        asked: Asked::Always,
        run: |i| i.table_checks().shape.clone(),
    },
    Entry {
        spec: &tables::REF_UNRESOLVED,
        asked: Asked::Always,
        run: |i| i.table_checks().ref_unresolved.clone(),
    },
    Entry {
        spec: &prose_commits::ID,
        asked: Asked::Always,
        run: |i| prose_commits::check(i.root(), i.nodes(), i.sources()),
    },
    Entry {
        spec: &checks::CATALOG_TYPE_UNKNOWN,
        asked: Asked::Always,
        run: |i| checks::catalog_type_unknown(i.sources()),
    },
    Entry {
        spec: &checks::CATALOG_ARTIFACT_MALFORMED,
        asked: Asked::Always,
        run: |i| checks::catalog_artifact_malformed(i.sources()),
    },
    Entry {
        spec: &checks::CATALOG_ARTIFACT_UNROUTABLE,
        asked: Asked::Always,
        run: |i| checks::catalog_artifact_unroutable(i.sources(), &i.declared_vaults()),
    },
    Entry {
        spec: &checks::MALFORMED_TABLE,
        asked: Asked::Always,
        run: |i| checks::malformed_table(i.tables()),
    },
    Entry {
        spec: &checks::MALFORMED_REGEN_BLOCK,
        asked: Asked::Always,
        run: |i| checks::malformed_regen_block(i.regen_files()),
    },
    Entry {
        spec: &checks::ORPHAN_IN,
        asked: Asked::Always,
        run: |i| checks::orphan_in(i.nodes(), i.edges(), i.classes()).dated(),
    },
    Entry {
        spec: &checks::ONLY_INSTANCE_OF,
        asked: Asked::Always,
        run: |i| checks::only_instance_of(i.nodes(), i.edges(), i.classes()),
    },
    Entry {
        spec: &checks::CATALOG_UNCITED,
        asked: Asked::Always,
        run: |i| checks::catalog_uncited(i.sources(), i.cites()),
    },
    Entry {
        spec: &supersedes::SUPERSEDES_UNRESOLVED,
        asked: Asked::Always,
        run: |i| supersedes::supersedes_unresolved(i.decisions()),
    },
    Entry {
        spec: &uncited::DECISION_UNCITED,
        asked: Asked::Always,
        run: |i| {
            // Nothing can be uncited. Avoid collecting every tracked file
            // just to search for an empty set of decision names.
            if i.decisions().is_empty() {
                return Check::new(&uncited::DECISION_UNCITED, Vec::new());
            }
            let text = i.authored_text();
            let mut check =
                uncited::decision_uncited(i.decisions(), i.nodes(), i.prose_links(), &text.files);
            // The files git would have named are where most records are cited from (#3138).
            if let Some(why) = &text.unread {
                for v in &mut check.violations {
                    v.detail = format!(
                        "{} — but git could not be asked which files this repository tracks, so \
                         only `.yidam/`, `docs/` and the README were read for it: {why}",
                        v.detail
                    );
                }
            }
            check
        },
    },
    Entry {
        spec: &uncited::SOURCE_UNREGISTERED,
        asked: Asked::Always,
        run: |i| uncited::source_unregistered(i.sources(), i.nodes()),
    },
    Entry {
        spec: &checks::CLASS_ASSERTS_PURPOSE,
        asked: Asked::Always,
        run: |i| checks::class_asserts_purpose(i.classes()),
    },
    Entry {
        spec: &checks::CLASS_SHAPE_SHARED,
        asked: Asked::Always,
        run: |i| checks::class_shape_shared(i.classes()),
    },
    Entry {
        spec: &checks::CLASS_CLAIM_UNCOUNTED,
        asked: Asked::Always,
        run: |i| checks::class_claim_uncounted(i.classes()),
    },
    Entry {
        spec: &checks::CLAIM_PROPERTY_UNDECLARED,
        asked: Asked::Always,
        run: |i| checks::claim_property_undeclared(i.nodes(), i.classes()),
    },
    Entry {
        spec: &checks::FOUNDATIONAL_FIELD_MISSPELLED,
        asked: Asked::Always,
        run: |i| checks::foundational_field_misspelled(i.classes()),
    },
    Entry {
        spec: &checks::FOUNDATIONAL_TYPE_MALFORMED,
        asked: Asked::Always,
        run: |i| checks::foundational_type_malformed(i.classes()),
    },
    Entry {
        spec: &checks::RESOLUTION_ANNOTATION_MALFORMED,
        asked: Asked::Always,
        run: |i| checks::resolution_annotation_malformed(i.annotations()),
    },
    Entry {
        spec: &checks::RESOLUTION_ANNOTATION_DECIDES,
        asked: Asked::Always,
        run: |i| checks::resolution_annotation_decides(i.annotations()),
    },
    Entry {
        spec: &checks::RESOLUTION_ELECTOR_UNREGISTERED,
        asked: Asked::Always,
        run: |i| checks::resolution_elector_unregistered(&i.sangha().resolutions, i.registered()),
    },
    Entry {
        spec: &checks::RESOLUTION_EXECUTOR_UNRECORDED,
        asked: Asked::Always,
        run: |i| {
            checks::resolution_executor_unrecorded(&i.sangha().resolutions, i.keys_bind_seats())
        },
    },
    Entry {
        spec: &checks::RESOLUTION_DELIBERATION_UNRECORDED,
        asked: Asked::Always,
        run: |i| {
            checks::resolution_deliberation_unrecorded(
                &i.sangha().resolutions,
                i.deliberation_asked(),
            )
        },
    },
    Entry {
        spec: &independence::RESOLUTION_INDEPENDENCE_MISMATCH,
        asked: Asked::Always,
        run: |i| independence::independence_mismatch(i.independence_audits()),
    },
    Entry {
        spec: &elector_receipt::ELECTOR_RECEIPT_DISAGREES,
        asked: Asked::Always,
        run: |i| elector_receipt::elector_receipt_disagrees(i.receipt_audits()),
    },
    Entry {
        spec: &attest::ELECTOR_SIGNATURE_UNVERIFIED,
        asked: Asked::Always,
        run: |i| attest::elector_signature_unverified(i.attestations()),
    },
    Entry {
        spec: &articles::DOMAIN_ARTICLE_VIOLATED,
        asked: Asked::Always,
        run: |i| i.article_checks().domain_article_violated.clone(),
    },
    Entry {
        spec: &articles::DOMAIN_ARTICLE_EDITED,
        asked: Asked::Always,
        run: |i| i.article_checks().domain_article_edited.clone(),
    },
    Entry {
        spec: &articles::DOMAIN_ARTICLE_UNPROVEN,
        asked: Asked::Always,
        run: |i| i.article_checks().domain_article_unproven.clone(),
    },
    Entry {
        spec: &articles::DOMAIN_ARTICLE_UNVERIFIABLE,
        asked: Asked::Always,
        run: |i| i.article_checks().domain_article_unverifiable.clone(),
    },
    Entry {
        spec: &scope::RESOLUTION_SCOPE_UNHELD,
        asked: Asked::Always,
        run: |i| i.scope_checks().resolution_scope_unheld.clone(),
    },
    Entry {
        spec: &scope::RESOLUTION_SCOPE_UNVERIFIABLE,
        asked: Asked::Always,
        run: |i| i.scope_checks().resolution_scope_unverifiable.clone(),
    },
    Entry {
        spec: &scope::RESOLUTION_TIP_UNREACHABLE,
        asked: Asked::Always,
        run: |i| scope::tip_unreachable(i.root(), i.scope_audits()),
    },
    Entry {
        spec: &lineage::ELECTOR_BASELINE_UNMET,
        asked: Asked::Always,
        run: |i| i.lineage_checks().elector_baseline_unmet.clone(),
    },
    Entry {
        spec: &lineage::ELECTOR_BASELINE_UNDECLARED,
        asked: Asked::Always,
        run: |i| i.lineage_checks().elector_baseline_undeclared.clone(),
    },
    Entry {
        spec: &lineage::ELECTOR_HOLDS_UNADOPTED,
        asked: Asked::Always,
        run: |i| i.lineage_checks().elector_holds_unadopted.clone(),
    },
    Entry {
        spec: &commitments::ELECTOR_COMMITMENTS_ABSENT,
        asked: Asked::Always,
        run: |i| i.commitment_checks().elector_commitments_absent.clone(),
    },
    Entry {
        spec: &commitments::ELECTOR_COMMITMENTS_MALFORMED,
        asked: Asked::Always,
        run: |i| i.commitment_checks().elector_commitments_malformed.clone(),
    },
    Entry {
        spec: &commitments::ELECTOR_POSITION_UNINDEXED,
        asked: Asked::Always,
        run: |i| i.commitment_checks().elector_position_unindexed.clone(),
    },
    Entry {
        spec: &commitments::ELECTOR_COMMITMENT_VANISHED,
        asked: Asked::Always,
        run: |i| i.commitment_checks().elector_commitment_vanished.clone(),
    },
    Entry {
        spec: &checks::BROKEN_PROSE_LINK,
        asked: Asked::Always,
        run: |i| {
            let at = (i.root(), i.moves());
            checks::broken_prose_link_with_rows(i.prose_links(), at, i.declared_tables())
        },
    },
    Entry {
        spec: &checks::BROKEN_OBJECT_LINK,
        asked: Asked::Always,
        run: |i| checks::broken_object_link(i.object_links()),
    },
    Entry {
        spec: &line_citations::DEAD_LINE_CITATION,
        asked: Asked::Always,
        run: |i| line_citations::dead_line_citation(i.line_citations()),
    },
    Entry {
        spec: &line_citations::SLID_LINE_CITATION,
        asked: Asked::Always,
        run: |i| line_citations::slid_line_citation(i.line_citations()),
    },
    Entry {
        spec: &line_citations::CITATION_LABEL_NOT_CITED,
        asked: Asked::Always,
        run: |i| line_citations::citation_label_not_cited(i.line_citations()),
    },
    Entry {
        spec: &line_citations::UNVERIFIED_LINE_CITATION,
        asked: Asked::Always,
        run: |i| line_citations::unverified_line_citation(i.line_citations()),
    },
    Entry {
        spec: &line_citations::CITATION_RANGE_STATED_TWICE,
        asked: Asked::Always,
        run: |i| line_citations::citation_range_stated_twice(i.line_citations()),
    },
    Entry {
        spec: &checks::UNAUTHORED_PROSE_LINK,
        asked: Asked::Always,
        run: |i| checks::unauthored_prose_link(i.unauthored()),
    },
    Entry {
        spec: &checks::AUTHORSHIP_REGION_STALE,
        asked: Asked::Always,
        run: |i| checks::authorship_region_stale(i.stale_regions()),
    },
    Entry {
        spec: &checks::POLICY_OVERRIDE,
        asked: Asked::Always,
        run: |i| checks::policy_override(i.policy_overrides()),
    },
    Entry {
        spec: &skills::SKILL_STATUS_UNSTATED,
        asked: Asked::Always,
        run: |i| skills::skill_status_unstated(i.skills()),
    },
    // The question set beside the corpus, where there is one (#2654).
    Entry {
        spec: &questions::QUESTION_SET_MALFORMED,
        asked: Asked::Always,
        run: |i| i.question_checks().question_set_malformed.clone(),
    },
    Entry {
        spec: &questions::QUESTION_CITE_UNRESOLVED,
        asked: Asked::Always,
        run: |i| i.question_checks().question_cite_unresolved.clone(),
    },
    Entry {
        spec: &questions::QUESTION_UNSUPPORTED,
        asked: Asked::Always,
        run: |i| i.question_checks().question_unsupported.clone(),
    },
    // The goal set `bench` scores, where there is one (#2902).
    Entry {
        spec: &goals::GOAL_NODE_MISSING,
        asked: Asked::Always,
        run: |i| goals::goal_node_missing(i),
    },
    // The typed calculator arm, refused from the manifest rather than from a step (#1099). Two
    // of the three are in the report only where the build has a typechecker; see
    // `Asked::WithTypechecker`.
    Entry {
        spec: &calculators::CALCULATOR_SCRIPT,
        asked: Asked::Always,
        run: |i| i.calculator_checks().calculator_script.clone(),
    },
    Entry {
        spec: &calculators::CALCULATOR_SCOPE,
        asked: Asked::WithTypechecker,
        run: |i| i.calculator_checks().calculator_scope.clone(),
    },
    Entry {
        spec: &calculators::CALCULATOR_TYPE,
        asked: Asked::WithTypechecker,
        run: |i| i.calculator_checks().calculator_type.clone(),
    },
    Entry {
        spec: &commits::UNRECOGNIZED_VERB,
        asked: Asked::WithCommits,
        run: |i| {
            let range = i.opts().range.as_deref();
            let read = crate::git::subjects::read_subjects(i.root(), range.as_slice());
            let subjects = match unread::asked(i.root(), read) {
                Ok(subjects) => subjects,
                Err(why) => return commits::unread(range, &why),
            };
            // `[object] paths`, or one register if the repository declares no object — which
            // is every repository that has not written the key, and every one that ran this
            // before the key existed.
            let registers = crate::kuten::Registers::of_repo(i.root());
            commits::unrecognized_verb(&subjects, &registers)
        },
    },
];

/// Drop every finding about a file whose bytes did not parse, except the one that says so.
///
/// **The second half of [`checks::malformed_yaml`], and the half without which it makes the
/// report worse.** A file the parser rejected reached every other check as an empty record,
/// and what those checks reported is what they made of the emptiness rather than of the file:
/// one unclosed quote produced eight findings across six checks, opening with `missing-class`
/// against a file whose first line is a `class:` field. Adding a ninth finding and leaving the
/// eight in place would bury the only one that can be acted on.
///
/// **Applied to the report rather than to the inputs**, and that is the design decision. The
/// obvious alternative — keep the unparsed files out of the slices the checks are handed —
/// changes what those checks conclude about *other* files. `unlicensed-edge` and
/// `edge-target-class` resolve link targets through an index built from the node list, so
/// withholding one node would silently stop checking every well-formed node that points at
/// it. `citations` reads a node's markdown links straight out of its bytes and does not need
/// the parse at all, so withholding one would throw away citations that are still perfectly
/// legible. Both are new mistakes about files that parse, made in order to hide findings about
/// one that does not. Filtering the findings themselves cannot do that: nothing but the
/// unreadable file's own entries changes.
///
/// **What still gets through, and should.** A check whose subject is a different file is left
/// alone even when the unreadable one is why it fired. Breaking the one instance citing a
/// catalog entry leaves `catalog-uncited` reporting that nothing draws on that entry — because
/// the citation is a `links:` entry, and while the file does not parse there is no reading
/// under which it does cite. That is a true statement about
/// what the corpus can be shown to say, it is a Warn and does not gate, and it goes away when
/// the quote is closed. Suppressing it would mean deciding that an unreadable file is evidence
/// for the claims made about it, which is the whole mistake #676 is about.
///
/// It also cannot fall behind the registry. A check added next year is covered without knowing
/// this function exists, which a per-check `if malformed { continue }` in thirty-seven places
/// could not promise for long.
///
/// **All four records, since #1056.** The catalog and decision arms are the same argument on
/// files that had no model when this was written: an entry whose header did not parse carries
/// no `retrieved:` and no `ttl_days:`, so `catalog-expired` and `catalog-uncited` would each
/// report what they made of the absence, and the only finding worth reading would be the one
/// saying nobody read the file.
fn suppress_unparsed(
    all: &mut [Check],
    corpus: &crate::corpus::Corpus,
    universal: &crate::universal::Universal,
) {
    // Takes the corpus rather than the four slices: the set below has to be every record
    // `malformed-yaml` can report, and a fifth record type added to that check and not to this
    // one would put #676's contradictory findings straight back on the new kind of file.
    //
    // `universal.yml` is the fifth file that check reports and is not one of those records, so
    // it arrives beside them. Nothing reports a finding against it today — `prose_views`
    // excludes it by name, and the property checks it governs report against the *instance* —
    // so this line suppresses nothing. It is here because the invariant above is about what
    // `malformed-yaml` can report and not about what happens to be reported elsewhere, and the
    // day a check does name this file is the day the omission would be invisible.
    let unparsed: HashSet<&str> = corpus
        .nodes()
        .iter()
        .filter(|n| n.malformed.is_some())
        .map(|n| n.rel.as_str())
        .chain(
            corpus
                .classes()
                .iter()
                .filter(|c| c.malformed.is_some())
                .map(|c| c.rel.as_str()),
        )
        .chain(
            corpus
                .sources()
                .iter()
                .filter(|s| s.malformed.is_some())
                .map(|s| s.rel.as_str()),
        )
        .chain(
            corpus
                .decisions()
                .iter()
                .filter(|d| d.malformed.is_some())
                .map(|d| d.rel.as_str()),
        )
        .chain(universal.malformed().map(|_| crate::universal::REL))
        .collect();
    if unparsed.is_empty() {
        return;
    }
    for check in all.iter_mut().filter(|c| c.id != checks::MALFORMED_YAML.id) {
        check
            .violations
            .retain(|v| !unparsed.contains(file_of(&v.node)));
    }
}

/// The file a finding is about, where the finding names a line inside it.
///
/// `claim-tag-malformed` and the line-citation checks report against `path:line`, because the
/// point of those findings is to go and fix that line. Comparing the whole string against a
/// path would leave exactly those findings behind on an unreadable file — the ones scanning
/// its prose, which is the part of it that still reads.
/// Through [`json::node_line`], because the report already had to answer this: a second copy
/// of what a `path:line` identity means is how the suppression and the span come to disagree
/// about which file a finding names.
fn file_of(node: &str) -> &str {
    json::node_line(node).map_or(node, |(file, _)| file)
}

/// [`checks::orphan_in`], with each finding dated and aged.
///
/// The check is pure and stays that way; the history is read here, where there is a
/// repository to read it from. Three properties are deliberate:
///
/// **The replay runs only when there is something to date.** A corpus with no orphans has
/// nothing to explain, and the common case should not pay for the uncommon one.
///
/// **A date, not a day count.** An age in days is a function of when you ask, so the same
/// corpus would render differently every day and no golden could pin it — the same reason
/// `index-status` reports `built_at` and lets its client do the arithmetic.
///
/// **A commit count, which is not the same thing.** It is a function of HEAD rather than of
/// the wall clock, so it is reproducible from the repository alone, and it is the unit the
/// distinction is actually drawn in: a node uncited for five commits is a sweep in
/// progress, one uncited for two hundred is over-collection, and a percentage cannot tell
/// them apart. That count is what [`Check::severity_of`] escalates on.
fn date_orphans(root: &Path, check: &mut Check) {
    if check.violations.is_empty() {
        return;
    }
    let ages = match history::uncited_age_over(root) {
        Ok(ages) => ages,
        // An orphan nobody could date is one `escalate_after` cannot reach, so it says why
        // (#3106).
        Err(why) => {
            if let Some(why) = unread::reason(root, &why) {
                for v in &mut check.violations {
                    v.detail = format!(
                        "{} — git could not be asked how long it has been uncited: {why}",
                        v.detail
                    );
                }
            }
            return;
        }
    };
    for v in &mut check.violations {
        let Some(age) = ages.get(&v.node).filter(|a| a.ts > 0) else {
            continue;
        };
        // Reuses the exporters' civil-date conversion rather than adding a second one; the
        // calendar arithmetic is the kind that is wrong in one copy and right in the other.
        // The clock half is dropped — a day is the resolution anyone reads an orphan's age
        // at.
        let iso = crate::cmd::export::unix_to_iso(age.ts as u64);
        let day = iso.split('T').next().unwrap_or(&iso);
        v.detail = format!(
            "{} — uncited since {day}, {} commit(s)",
            v.detail, age.commits
        );
        v.age = Some(age.clone());
    }
}

/// Today as `YYYY-MM-DD`.
///
/// The single point at which the wall clock enters this command. Everything downstream takes
/// the date as an argument, so a report is testable and a golden is stable — the one thing a
/// wall-clock feature must not do is make its own tests depend on the day they run.
fn today_iso() -> String {
    let iso = crate::cmd::export::unix_to_iso(crate::dates::today_days() as u64 * 86_400);
    iso.split('T').next().unwrap_or_default().to_string()
}

/// Write the baseline for this run, carrying forward the clock on entries that already
/// stood, and starting one on each that has none this history can read.
///
/// One place, so `--bless` and `--init-baseline` cannot come to disagree about what a
/// blessing preserves — and what it preserves is the part that constrains it.
///
/// Refused where git could not read the corpus's history (#3106): each new entry's clock starts
/// at its last commit, and one written without a clock never expires.
fn bless(root: &Path, all: &[Check]) -> Result<baseline::Baseline> {
    let previous = baseline::Baseline::load(root)?;
    let commits = match history::read_corpus_commits(root) {
        Ok(commits) => commits,
        Err(why) => match unread::reason(root, &why) {
            Some(why) => anyhow::bail!(
                "{} was not written: git could not be asked which commit its entries date \
                 from — {why}",
                baseline::RELATIVE
            ),
            None => Vec::new(),
        },
    };
    let lost = baseline::lost_clocks(root, [&previous], &commits);
    let b = baseline::Baseline::blessed(all, &previous, &commits, &lost, &unasked(all));
    b.write(root)?;
    Ok(b)
}

/// The lines a bless kept from a leading block no release's header matched, so a person can
/// check once that what it kept as the argument is theirs (RFC-0066 §5.1).
fn kept_lines(b: &baseline::Baseline) {
    if b.kept_unmatched.is_empty() {
        return;
    }
    println!(
        "kept {} line(s) above the first key that match no header yidam wrote, as this \
         repository's argument — check them once:",
        b.kept_unmatched.len()
    );
    for line in &b.kept_unmatched {
        println!("  {line}");
    }
}

/// The ratchet's verdict as one line, the expiry argument included when it fails.
fn verdict(d: &baseline::Diff) -> String {
    let counts = format!(
        "lint: {} introduced, {} expired, {} stale",
        d.introduced.len(),
        d.expired.len(),
        d.resolved.len()
    );
    if d.argument.fails() {
        format!("{counts}, expire_after not argued by a decision record")
    } else {
        counts
    }
}

/// What `--warn` says in place of a verdict.
fn warn_line(findings: usize) -> String {
    format!("lint: {findings} finding(s) (reported, not failing)")
}

/// The ratchet's verdict where it agrees with the run.
fn clean_line(all: &[Check]) -> String {
    let n: usize = all.iter().map(|c| c.violations.len()).sum();
    let errs: usize = all
        .iter()
        .map(|c| c.violations.iter().filter(|v| c.gates(v)).count())
        .sum();
    if errs > 0 {
        format!("lint: {n} finding(s); {errs} error(s), all baselined — no regression")
    } else {
        format!("lint: {n} finding(s), no errors")
    }
}

/// One line naming the baseline entries under a check this run did not ask, where there are any.
///
/// A gate that stays green over entries it never looked at owes the reader the list, and the
/// check to ask for — `--commits`, or a build with the feature — is the id in brackets.
///
/// Beside it, the ones it asked about and could not decide on this machine. The findings of
/// `quotation-unchecked` say why, one quotation at a time (#3354).
fn carried_lines(d: &baseline::Diff) -> Vec<String> {
    let line = |entries: &[(String, String)], said: &str| {
        let mut ids: Vec<&str> = entries.iter().map(|(id, _)| id.as_str()).collect();
        ids.dedup();
        (!ids.is_empty()).then(|| {
            format!(
                "lint: {} baseline entry(ies) {said}: {}",
                entries.len(),
                ids.join(", ")
            )
        })
    };
    let lines = [
        line(&d.carried, "carried, not compared — this run did not ask"),
        line(
            &d.undecided,
            "kept, not compared — this machine cannot decide them, and quotation-unchecked \
             says why",
        ),
    ];
    lines.into_iter().flatten().collect()
}

/// Refuse the four files [`run_checks`] reads as empty when they do not load.
///
/// The checks degrade on each, so the editor keeps answering mid-edit. A command with an error
/// channel calls this before it runs them, so a typo is reported as the file it is in and not
/// as whatever the checks find without that file. `lint` gates on the result, `propose` drafts
/// commits from it and `cycle` lists it as blocked (#2007). The language server publishes
/// what the degraded checks find, since it is the caller the degrade is for, and asks this only
/// before it offers a repair.
pub(crate) fn refuse_unloadable(root: &Path, config: &crate::config::Config) -> Result<()> {
    // The manifest degrades to the built-ins. A gate reading that would re-scan every region
    // the file declares and report the flood as a corpus that got worse, rather than as a
    // file with a typo in it.
    crate::authorship::Authorship::load(root)?;
    // `.yidam/tonpa.toml` likewise (#1616). The pin, ask and prose-commit checks degrade to
    // no dependencies, so a typo in it would read as a corpus that depends on nothing.
    crate::deps::load_config(&crate::paths::tonpa_config_path(root))?;
    // `.yidam/tonpa/tonpa.lock` too (#1995): it names every fetched dependency the citation
    // checks read, and they degrade to none, so a lock that does not load would report every
    // citation into one as unresolved rather than report the lock.
    crate::deps::load_lock(&crate::paths::tonpa_lock_path(root))?;
    // `.yidam/config.toml` last (#2318). Every table refuses a key it does not know, so one
    // typo fails the whole file, and the checks would run on the defaults: a misspelled key
    // beside `escalate_after` would pass a gate that ignored `escalate_after`.
    config.strict()?;
    Ok(())
}

pub fn lint(root: Option<&std::path::Path>, opts: Options) -> Result<()> {
    if opts.format.is_annotated() {
        return crate::annotate::finish(opts.format, || annotated::run(root, &opts));
    }
    let root = crate::paths::resolve_root(root)?;
    // Same reason as `graph_check`: `lint` reported "0 finding(s), no errors" from an empty
    // directory that was not a repository at all.
    crate::paths::require_yidam_repo(&root)?;
    refuse_unloadable(&root, &crate::config::Config::at(&root))?;
    crate::git::subjects::refuse_unknown_range(&root, opts.range.as_deref())?;
    let sides = match opts.resolve {
        false => None,
        // Read before the checks run, so a merge that cannot be made is refused first.
        true => match resolve::read(&root)? {
            None => {
                let said = format!("No conflict in {}. Nothing to resolve.", baseline::RELATIVE);
                match opts.format.is_json() {
                    true => crate::stderr::log_line!("{said}"),
                    false => println!("{said}"),
                }
                None
            }
            sides => sides,
        },
    };
    let mut all = run_checks(&root, &opts);
    if let Some(sides) = sides {
        let said = resolve::write(&root, &sides, &all)?;
        // The JSON report is stdout's whole content.
        match opts.format.is_json() {
            true => crate::stderr::log_text!("{said}"),
            false => print!("{said}"),
        }
    }
    if opts.fix {
        match fix::run(&root, &opts, all)? {
            Some(after) => all = after,
            // `--dry-run`: the diff was the answer, and nothing on disk changed to gate on.
            None => return Ok(()),
        }
    }

    // JSON short-circuits the prose path entirely rather than interleaving with it: the
    // text output is a contract of its own, and a report that half-prints is worse than
    // either. It is byte-identical to what it has always been except for one opening line,
    // printed only when the corpus sets `[lint] escalate_after` (#1584).
    //
    // The EXIT CODE is deliberately shared. A gate that gates differently depending on how
    // you asked for the answer is not a gate, so the verdict below is computed the same way
    // and returned the same way in both modes — only the rendering differs.
    if opts.format.is_json() {
        return lint_json(&root, &all, &opts);
    }

    if opts.init_baseline {
        if baseline::path(&root).exists() {
            println!(
                "{} already exists — left alone",
                baseline::path(&root).display()
            );
            return Ok(());
        }
        let b = bless(&root, &all)?;
        let count: usize = b.violations.values().map(|v| v.len()).sum();
        kept_lines(&b);
        println!(
            "wrote {count} inherited violation(s) into {}",
            baseline::path(&root).display()
        );
        println!(
            "this records what was already true today, so that the next one is attributable\n\
             to the commit that introduced it — it does not fix anything"
        );
        return Ok(());
    }

    if opts.bless {
        let b = bless(&root, &all)?;
        let count: usize = b.violations.values().map(|v| v.len()).sum();
        kept_lines(&b);
        println!(
            "blessed {count} error-severity violation(s) into {}",
            baseline::path(&root).display()
        );
        let carried: usize = unasked(&all)
            .iter()
            .filter_map(|id| b.violations.get(*id))
            .map(Vec::len)
            .sum();
        if carried > 0 {
            println!(
                "{carried} of them carried from the previous baseline, under checks this run did not ask"
            );
        }
        let kept: usize = all
            .iter()
            .map(|c| baseline::pair(c, b.entries(c.id), &[]).kept.len())
            .sum();
        if kept > 0 {
            println!(
                "{kept} of them kept from the previous baseline, because this machine cannot \
                 decide them — quotation-unchecked says why"
            );
        }
        if b.clocks_started > 0 {
            println!(
                "{} of them had no `since` that this history holds, so their clock starts now",
                b.clocks_started
            );
        }
        println!(
            "this records the corpus's current state as its inherited debt — it does not fix it"
        );
        return Ok(());
    }

    // Above every block, so the number that decides which findings fail is read before
    // the findings are (#1584).
    if let Some(line) = escalate_after_line(&all) {
        println!("{line}");
    }
    report(&all, &opts);

    // Before the gate, which reads the baseline: `--warn` reports and exits 0, so a
    // baseline that does not parse must not be able to fail it (#1623).
    if opts.warn_only {
        let n: usize = all.iter().map(|c| c.violations.len()).sum();
        crate::stderr::log_line!("{}", warn_line(n));
        return Ok(());
    }

    let d = baseline::gate(&root, &all)?.diff;
    for line in d.unaged_line().into_iter().chain(d.lost_lines()) {
        crate::stderr::log_line!("{line}");
    }

    if d.is_clean() {
        println!("{}", clean_line(&all));
        for line in carried_lines(&d) {
            println!("{line}");
        }
        if let Some(line) = d.argument.line() {
            println!("{line}");
        }
        return Ok(());
    }
    for line in carried_lines(&d) {
        crate::stderr::log_line!("\n{line}");
    }
    if let Some(line) = d.argument.line() {
        crate::stderr::log_line!("\n{line}");
    }

    if !d.introduced.is_empty() {
        crate::stderr::log_line!("\nnot in the baseline — introduced by this change:");
        for i in &d.introduced {
            crate::stderr::log_line!("  [{}] {}", i.check, i.node);
        }
    }
    if !d.expired.is_empty() {
        crate::stderr::log_line!(
            "\nbaselined, and out of time — the corpus agreed to deal with these:"
        );
        for e in &d.expired {
            crate::stderr::log_line!(
                "  [{}] {} — baselined {} commit(s) ago",
                e.check,
                e.node,
                e.commits
            );
        }
        // Deliberately does not offer `--bless`. Blessing carries the original `since`
        // forward rather than restamping it, so it would print a reassuring line and
        // change nothing — the two ways out are to fix the finding or to argue, in a
        // decision record, for more time (RFC-0066 §5.2).
        crate::stderr::log_line!(
            "\nA baseline is a scheduled repayment, not a permanent exemption, and blessing\n\
             again will not clear these — the clock runs from when the debt was first\n\
             accepted. Fix them, or write a decision record that argues why this corpus\n\
             needs longer and states the new `expire_after`, raise the baseline's\n\
             `expire_after` to match, and name the record in `expire_record`."
        );
    }
    if !d.resolved.is_empty() {
        crate::stderr::log_line!(
            "\nin the baseline but no longer occurring — the baseline is stale:"
        );
        for (check, node) in &d.resolved {
            crate::stderr::log_line!("  [{check}] {node}");
        }
        crate::stderr::log_line!(
            "\nfixing a violation is good; leaving it listed is not. A baseline permitted to be\n\
             wrong drifts, and one that over-lists silently re-permits what it over-lists."
        );
    }
    // Only when blessing would actually do something. An expired entry is not fixed by
    // re-recording it, and telling somebody otherwise sends them round a loop.
    if !d.introduced.is_empty() || !d.resolved.is_empty() {
        crate::stderr::log_line!(
            "\nrun `yidam lint --bless` to record the current state as the new baseline."
        );
    }
    Err(GateFailed::saying(verdict(&d)).into())
}

/// The JSON path: same checks, same baseline, same verdict, same exit code.
fn lint_json(root: &Path, all: &[Check], opts: &Options) -> Result<()> {
    if opts.init_baseline && baseline::path(root).exists() {
        return crate::report::emit(
            root,
            serde_json::json!({
                "blessed": { "recorded_violations": 0, "wrote": false,
                             "path": baseline::path(root).display().to_string() }
            }),
        );
    }

    if opts.bless || opts.init_baseline {
        // Blessing writes a file and reports what it recorded; there is no gate to
        // report on, and pretending otherwise would put `passed: true` on a run that
        // checked nothing.
        let b = bless(root, all)?;
        let recorded: usize = b.violations.values().map(|v| v.len()).sum();
        return crate::report::emit(
            root,
            serde_json::json!({
                "blessed": { "recorded_violations": recorded, "wrote": true,
                             "path": baseline::path(root).display().to_string() }
            }),
        );
    }

    let (report, d) = gated_report(root, all, opts.warn_only)?;
    crate::report::emit(root, report)?;
    if !opts.warn_only {
        for line in d.unaged_line().into_iter().chain(d.lost_lines()) {
            crate::stderr::log_line!("{line}");
        }
    }

    // Same verdict as the text path, and the same silence about it on success.
    if opts.warn_only || d.is_clean() {
        return Ok(());
    }
    Err(GateFailed::saying(verdict(&d)).into())
}

/// The report `lint_json` emits on its gating path, and the diff its exit code reads.
///
/// Under `--warn` a baseline that cannot be read does not fail the run: `--warn` exits 0,
/// so the report is computed against an empty baseline and says so in
/// `gate.baseline_unreadable` (#1651). Without `--warn` the same baseline is the error it
/// is on every other route that gates, and nothing is reported.
fn gated_report(
    root: &Path,
    all: &[Check],
    warn_only: bool,
) -> Result<(json::LintReport, baseline::Diff)> {
    if !warn_only {
        let g = baseline::gate(root, all)?;
        return Ok((json::build(root, all, &g.baseline, &g.diff), g.diff));
    }
    let (g, unreadable) = baseline::gate_or_empty(root, all);
    let report = json::build(root, all, &g.baseline, &g.diff);
    let report = match unreadable {
        Some(reason) => report.over_unreadable_baseline(reason),
        None => report,
    };
    Ok((report, g.diff))
}

/// The `[lint] escalate_after` this run's checks were handed.
///
/// Taken from the checks rather than read from `config.toml` again, so the number a report
/// names is the one that decided its severities. A second read could see a file saved after
/// the checks ran (`serve --lsp` builds its report after running them), or parse differently
/// from [`input::Input::config`]. [`run_checks`] hands one value to every check, and a
/// malformed config hands none.
pub(crate) fn escalate_after(all: &[Check]) -> Option<usize> {
    all.iter().find_map(|c| c.escalate_after)
}

/// The line that opens a text report when the corpus has set `escalate_after` (#1584).
///
/// RFC-0024 forbids only a *silent loosening*, and this key tightens the gate, so nothing
/// requires it to be shown. It is shown because the person asking why a build failed is
/// reading this output and not `config.toml`. RFC-0028's Erratum 9 records the decision.
///
/// Only when a check this run asked dates its findings. The line says a dated finding fails
/// the build, and a run with no such check has no dated finding to fail it.
fn escalate_after_line(all: &[Check]) -> Option<String> {
    let n = escalate_after(all)?;
    all.iter().any(|c| c.escalation_eligible).then(|| {
        format!(
            "lint: `[lint] escalate_after = {n}` in .yidam/config.toml — a dated finding older \
             than {n} corpus commit(s) fails the build"
        )
    })
}

fn report(all: &[Check], opts: &Options) {
    for check in all {
        if check.passed() {
            continue;
        }
        // The block is headed at the *highest* severity it contains, not at the check's
        // declared one. A check that is Info because a young finding is usually fine must
        // not print INFO above one that has aged into failing the build.
        println!(
            "\n{} [{}] {} — {} finding(s)",
            check.effective_severity().as_str().to_uppercase(),
            check.id,
            check.title,
            check.violations.len()
        );
        if opts.explain {
            println!("  {}", check.rationale);
            // Only where it is true, and only under `--explain`: a line on every block saying
            // a check *cannot* escalate would be forty-odd lines of nothing. The whole
            // population is readable from `--format json`, which reports passing checks too;
            // this is the answer for the check somebody is already looking at (#774).
            match (check.escalation_eligible, check.escalate_after) {
                (true, Some(n)) => println!(
                    "  these findings carry a clock: past {n} corpus commit(s) one escalates \
                     to an error"
                ),
                (true, None) => println!(
                    "  these findings carry a clock, so `[lint] escalate_after` would reach \
                     them; unset, nothing escalates"
                ),
                (false, _) => {}
            }
        }
        for v in &check.violations {
            // Marked per finding, because within one escalated block the escalated
            // findings and their younger siblings are printed side by side and the header
            // can no longer distinguish them.
            let escalated = if check.severity_of(v) != check.severity {
                format!(" [{}]", check.severity_of(v).as_str().to_uppercase())
            } else {
                String::new()
            };
            println!("  {}: {}{escalated}", v.node, v.detail);
        }
    }
}

/// Every check's id and the severity its spec declares, asked or not, in roster order.
pub(crate) fn declared() -> impl Iterator<Item = (&'static str, Severity)> {
    ROSTER.iter().map(|e| (e.spec.id, e.spec.severity))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::TempDir;

    /// #2318: one unknown key fails the whole config, and the commands refuse it by name
    /// rather than run the checks on the defaults. No file is nothing declared.
    #[test]
    fn a_config_that_does_not_load_is_refused_before_the_checks() {
        let tmp = clean_repo();
        assert!(refuse_unloadable(tmp.path(), &crate::config::Config::at(tmp.path())).is_ok());
        crate::git::fixture::write(
            tmp.path(),
            ".yidam/config.toml",
            "[lint]\nescalate_afterr = 3\n",
        );
        let err = format!(
            "{:#}",
            refuse_unloadable(tmp.path(), &crate::config::Config::at(tmp.path())).unwrap_err()
        );
        assert!(
            err.contains("config.toml") && err.contains("escalate_afterr"),
            "{err}"
        );
        crate::git::fixture::write(
            tmp.path(),
            ".yidam/config.toml",
            "[lint]\nescalate_after = 3\n",
        );
        assert!(refuse_unloadable(tmp.path(), &crate::config::Config::at(tmp.path())).is_ok());
    }

    /// A minimal well-formed corpus: two nodes pointing at each other.
    fn clean_repo() -> TempDir {
        let tmp = TempDir::new().unwrap();
        let corpus = tmp.path().join(".yidam/corpus");
        let class = corpus.join("reach");
        fs::create_dir_all(&class).unwrap();
        fs::write(corpus.join("reach.ont.yml"), "class: reach\n").unwrap();
        fs::write(
            class.join("alpha.yml"),
            "class: reach\nlabel: Alpha\ndescription: A.\nlinks:\n  - target: beta.yml\n    relationship: refines\n",
        )
        .unwrap();
        fs::write(
            class.join("beta.yml"),
            "class: reach\nlabel: Beta\ndescription: B.\nlinks:\n  - target: alpha.yml\n    relationship: refines\n",
        )
        .unwrap();
        tmp
    }

    /// A buffer for a file that is not on disk is linted as a node.
    ///
    /// The walk is what every check reads its paths from, so before #607 a buffer that had
    /// never been saved was a buffer no check saw: its findings were exactly none, which is
    /// what a clean node's are. The dangling edge here is the difference made visible — it
    /// exists only in the overlay, and only a node the checks enumerated could have raised it.
    #[test]
    fn a_buffer_that_is_not_a_file_yet_is_still_a_node() {
        let tmp = clean_repo();
        let corpus = tmp.path().join(".yidam/corpus");
        let unsaved = corpus.join("reach/gamma.yml");
        assert!(!unsaved.exists());

        let mut overlay = Overlay::default();
        overlay.set(
            unsaved.clone(),
            "class: reach\nlabel: Gamma\ndescription: G.\nlinks:\n  - target: gone.yml\n    relationship: refines\n"
                .to_string(),
        );
        assert_eq!(overlay.unsaved_instances(&corpus), vec![unsaved.clone()]);

        let all = run_checks_with(tmp.path(), &Options::default(), &overlay);
        let dangling = all.iter().find(|c| c.id == "dangling-edge").unwrap();
        assert!(
            dangling
                .violations
                .iter()
                .any(|v| v.node.contains("reach/gamma.yml")),
            "{:?}",
            dangling.violations
        );
        // Nothing was written: the verdict is about a buffer and the tree is as it was.
        assert!(!unsaved.exists());
    }

    /// The predicate is the walker's, not a looser one.
    ///
    /// A class file, a buffer outside the corpus, a `.md` beside the nodes, and a buffer at
    /// the corpus root are each things the walk would not return, so the overlay must not
    /// return them either — or an editor with a `README.md` open under `.yidam/corpus/`
    /// would lint it as a node. A saved file is the walk's and is not repeated.
    #[test]
    fn unsaved_instances_apply_the_walkers_predicate() {
        let tmp = clean_repo();
        let corpus = tmp.path().join(".yidam/corpus");
        let mut overlay = Overlay::default();
        for p in [
            corpus.join("new.ont.yml"),
            corpus.join("root-level.yml"),
            corpus.join("reach/notes.md"),
            tmp.path().join("elsewhere/reach/x.yml"),
            corpus.join("reach/alpha.yml"),
        ] {
            overlay.set(p, String::new());
        }
        assert!(overlay.unsaved_instances(&corpus).is_empty());
    }

    /// A repository that has overridden nothing reports the check and no findings.
    #[test]
    fn a_corpus_with_no_policy_of_its_own_reports_no_override() {
        let tmp = clean_repo();
        let all = run_checks(tmp.path(), &Options::default());
        let c = all
            .iter()
            .find(|c| c.id == "policy-override")
            .expect("the check must report even when it passes");
        assert!(c.violations.is_empty(), "{:?}", c.violations);
    }

    /// **An override is visible and does not gate.** RFC-0024 settled that a local rule
    /// decides; this exists so that deciding cannot be done quietly, which is the remedy
    /// `.yidam/private-paths` applied to itself.
    #[test]
    fn an_overridden_decision_is_reported_at_info_and_gates_nothing() {
        let tmp = clean_repo();
        let dir = tmp.path().join(".yidam/policy");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("record.rego"),
            r#"package yidam.disclose.record

decision := {"allow": true, "deny": []}
"#,
        )
        .unwrap();

        let all = run_checks(tmp.path(), &Options::default());
        let c = all.iter().find(|c| c.id == "policy-override").unwrap();
        assert_eq!(c.violations.len(), 1, "{:?}", c.violations);
        assert!(c.violations[0].detail.contains("disclose/record"));
        assert!(c.violations[0].node.contains("record.rego"));
        assert_eq!(c.severity, Severity::Info);
        assert_eq!(c.violations[0].severity, Some(Severity::Info));
        // The whole point: it does not gate.
        assert_eq!(errors(&all), 0, "an override must not fail the build");
    }

    /// A policy that does not compile is **not** an empty override list.
    ///
    /// Swallowing the error here would turn a rule nobody can evaluate into a clean gate.
    /// `doctor` is where that failure is reported, and it reports it as a failure.
    #[test]
    fn a_policy_that_does_not_compile_is_not_reported_as_having_no_overrides() {
        let tmp = clean_repo();
        let dir = tmp.path().join(".yidam/policy");
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("broken.rego"),
            "package yidam.disclose.record
{{{
",
        )
        .unwrap();

        // The gate still runs and still reports every check — lint's subject is the corpus,
        // and a broken policy is not a corpus defect. What must NOT happen is the broken rule
        // being reported as "no overrides", which reads as a clean repository.
        let all = run_checks(tmp.path(), &Options::default());
        let c = all.iter().find(|c| c.id == "policy-override").unwrap();
        assert!(c.violations.is_empty());
        // `doctor` is the surface that calls it a failure; see `tests/suite/doctor.rs`.
    }

    /// Findings that gate — per violation, because residence time can escalate one
    /// finding of an Info check without escalating the check. Counting by `c.severity`
    /// here reported zero errors on a corpus the gate was failing.
    fn errors(checks: &[Check]) -> usize {
        checks
            .iter()
            .map(|c| c.violations.iter().filter(|v| c.gates(v)).count())
            .sum()
    }

    #[test]
    fn a_clean_corpus_produces_no_errors() {
        let tmp = clean_repo();
        let all = run_checks(tmp.path(), &Options::default());
        assert_eq!(errors(&all), 0, "{all:#?}");
    }

    // ── #928: the roster ────────────────────────────────────────────────────────

    /// **The report is the roster, in its order.**
    ///
    /// What an invocation reports is read off the roster without running it — [`unasked`]
    /// and `--explain` both do — so the checks a run produces have to be the entries it asks
    /// for, one each and in roster order. Which check an entry produces is held by
    /// [`every_entry_produces_the_check_its_spec_declares`], over every entry rather than the
    /// asked ones.
    ///
    /// Run with `commits: true` so every entry an invocation can ask for is asked for; a roster
    /// entry nothing exercises is a roster entry nothing holds to anything. The entries this
    /// *build* cannot ask for are excluded by the same [`Asked`] the roster declares, rather
    /// than by a number here — see [`asked_of`].
    #[test]
    fn the_roster_declares_the_id_each_entry_produces() {
        let tmp = clean_repo();
        let opts = Options {
            commits: true,
            ..Options::default()
        };
        let all = run_checks(tmp.path(), &opts);
        let declared = asked_of(&opts);
        assert_eq!(
            all.len(),
            declared.len(),
            "every entry this build asks for runs when `--commits` is asked for"
        );
        let reported: Vec<&str> = all.iter().map(|c| c.id).collect();
        assert_eq!(declared, reported);
    }

    /// **Every entry produces the check its spec declares** (#1630).
    ///
    /// An entry names the [`CheckSpec`] it reports under and a producer that builds its check
    /// from one. They are the same constant only if the entry reaches the right producer: a
    /// group producer answers several checks from one walk, and an entry that takes the
    /// neighbouring field of its `Checks` — as one indexing the wrong element of the array
    /// these used to return would have — is a silent mislabelling that renames a baseline
    /// entry's check and resolves the one it used to own. Its findings are someone else's
    /// and nothing about the report looks wrong.
    ///
    /// Every entry is run, asked or not: an entry this build's options or features would not
    /// ask for is still one a different invocation reports, and holding only the asked ones
    /// would leave a typechecker-only entry unheld in the default build. The producer's check
    /// is compared before [`run_checks`] escalates anything, so the severity compared is the
    /// producer's own.
    #[test]
    fn every_entry_produces_the_check_its_spec_declares() {
        let tmp = clean_repo();
        let opts = Options {
            commits: true,
            ..Options::default()
        };
        let overlay = Overlay::default();
        let corpus = crate::corpus::Corpus::open_with(tmp.path(), overlay.clone());
        let authorship = crate::authorship::Authorship::load_or_default(tmp.path());
        let input = input::Input::new(tmp.path(), &opts, &overlay, &corpus, &authorship);
        let wrong: Vec<String> = ROSTER
            .iter()
            .filter_map(|e| {
                let c = (e.run)(&input);
                let s = e.spec;
                let same = (c.id, c.title, c.severity, c.rationale)
                    == (s.id, s.title, s.severity, s.rationale);
                (!same).then(|| format!("the entry for `{}` produced `{}`", s.id, c.id))
            })
            .collect();
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// The ids the roster would report under `opts`, in order.
    ///
    /// Derived from the roster's own [`Asked`] rather than written down, because two of the
    /// conditions are not options at all: `calculator-scope` and `calculator-type` are in the
    /// report only where the build has a typechecker (#1099), so a count written here would be
    /// right in one of the two builds CI runs and wrong in the other.
    fn asked_of(opts: &Options) -> Vec<&'static str> {
        ROSTER
            .iter()
            .filter(|e| e.asked.of(opts))
            .map(|e| e.spec.id)
            .collect()
    }

    /// Two entries under one id is a report that describes the same invariant twice and a
    /// baseline that cannot tell which half it inherited.
    #[test]
    fn no_id_appears_in_the_roster_twice() {
        let mut seen: HashSet<&str> = HashSet::new();
        let dupes: Vec<&str> = ROSTER
            .iter()
            .map(|e| e.spec.id)
            .filter(|id| !seen.insert(id))
            .collect();
        assert!(dupes.is_empty(), "{dupes:?}");
    }

    /// **The conditional entry is left out, not reported empty.**
    ///
    /// `doctor` renders an unaskable question as `skipped`, and this is the case where lint
    /// must not: the baseline is keyed by check id, so a commit check reporting zero findings
    /// because nobody passed `--commits` would resolve every entry it owns and the next run
    /// with the flag would report them all as new. See [`Asked`].
    #[test]
    fn the_commit_check_is_absent_without_the_flag_and_present_with_it() {
        let tmp = clean_repo();
        let without: Vec<&str> = run_checks(tmp.path(), &Options::default())
            .iter()
            .map(|c| c.id)
            .collect();
        assert!(!without.contains(&"unrecognized-verb"), "{without:?}");
        assert_eq!(without, asked_of(&Options::default()));

        let with = run_checks(
            tmp.path(),
            &Options {
                commits: true,
                ..Options::default()
            },
        );
        assert!(with.iter().any(|c| c.id == "unrecognized-verb"));
    }

    #[test]
    fn every_check_reports_even_when_it_passes() {
        // A check that vanishes when it passes cannot be told from one that did not run.
        let tmp = clean_repo();
        let all = run_checks(tmp.path(), &Options::default());

        // Against a repository that *has* findings, rather than against a number written
        // here. The invariant is that a passing run reports the same checks a failing one
        // does; the literal was 46 and only ever recorded how many existed the day it was
        // typed.
        let dirty = repo_with_an_aged_orphan(6);
        let dirty_ids: HashSet<&str> = run_checks(dirty.path(), &Options::default())
            .iter()
            .map(|c| c.id)
            .collect();
        let clean_ids: HashSet<&str> = all.iter().map(|c| c.id).collect();
        assert_eq!(
            clean_ids, dirty_ids,
            "a passing run reports fewer checks than a failing one"
        );
        assert_eq!(all.len(), clean_ids.len(), "a check id was reported twice");
        let ids: HashSet<&str> = all.iter().map(|c| c.id).collect();
        assert!(ids.contains("dangling-edge"));
        assert!(ids.contains("catalog-used-by-declared"));
        assert!(ids.contains("class-asserts-purpose"));
        // Reported in a repository that has overridden nothing, which is every corpus until
        // somebody writes a rule — the same reason every other check here reports when it
        // passes: a check that vanishes cannot be told from one that did not run.
        assert!(ids.contains("policy-override"));
        // Reported in a repository with no sangha at all, which is the common case: a
        // check that disappears when there is nothing to check cannot be told from one
        // that was never wired in.
        assert!(ids.contains("resolution-annotation-malformed"));
        // Same reason, and the pair that reads the record's frontmatter rather than its
        // prose: a repository with no `electors.md` at all still hears both answer.
        assert!(ids.contains("resolution-elector-unregistered"));
        assert!(ids.contains("resolution-executor-unrecorded"));
        assert!(ids.contains("resolution-deliberation-unrecorded"));
        for id in [
            "domain-article-violated",
            "domain-article-edited",
            "domain-article-unproven",
            "domain-article-unverifiable",
        ] {
            assert!(ids.contains(id), "{id}");
        }
        // Same reason again, and this one is the most silent of all: RFC-0012's verification
        // is vacuous until a registry row binds a signing key, so a check that vanished when
        // it found no keys would be indistinguishable from one nobody wired in.
        assert!(ids.contains("elector-signature-unverified"));
        assert!(ids.contains("resolution-annotation-decides"));
        assert!(ids.contains("broken-prose-link"));
        assert!(ids.contains("unauthored-prose-link"));
        assert!(ids.contains("claim-tag-malformed"));
        // Reported in a repository whose REGEN blocks are all well formed, which is the
        // state every corpus is in until one is edited by hand.
        assert!(ids.contains("malformed-regen-block"));
        assert!(ids.contains("authorship-region-stale"));
        // The class contract. `clean_repo`'s ontology declares neither properties nor
        // edges, so all five pass here — which is the case worth pinning: silence is not a
        // contract, and a corpus whose ontology is not filled in must not be flooded.
        assert!(ids.contains("undeclared-property"));
        assert!(ids.contains("missing-property"));
        assert!(ids.contains("property-type"));
        assert!(ids.contains("unlicensed-edge"));
        assert!(ids.contains("edge-target-class"));
        // And the sixth, which reports in a repository with no `crates/` at all — the
        // common case, and the one where a check that vanished when it had nothing to read
        // could not be told from one that was never wired in.
        assert!(ids.contains("unimplemented-class"));
    }

    /// **Every rationale is prose, and the prose ships.** `--explain` prints it, `--format
    /// json` emits it as `checks[].rationale`, and `reports/checks.json` beside the report
    /// schema pins it verbatim — so a slip in a string literal here is a slip in a contract that
    /// is versioned separately from this binary. `unimplemented-class` shipped two lines of a
    /// `Class` struct literal spliced into the middle of its opening sentence (#709) and
    /// nothing complained: the literal is not raw, so an unindented newline and a
    /// `foundational_type: None,` are as valid to the compiler as any other bytes.
    ///
    /// Two shapes, both cheap. A **lone newline** is what unindented source pasted into a
    /// flowed paragraph looks like — the only break any rationale wants is the blank line
    /// between paragraphs, and two of them use it. And **Rust tokens outside backticks**: a
    /// rationale names `implemented_by:` and `vec![]` freely inside a code span, so the spans
    /// come out before the scan rather than the tokens being banned outright.
    #[test]
    fn no_rationale_carries_source_that_leaked_out_of_a_code_span() {
        let tmp = clean_repo();
        let opts = Options {
            // The commit check is the one not in the vec unconditionally, and its rationale
            // ships like every other.
            commits: true,
            ..Options::default()
        };
        for c in run_checks(tmp.path(), &opts) {
            let r = c.rationale;
            assert!(
                !r.replace("\n\n", "").contains('\n'),
                "{}: the rationale breaks a line outside a paragraph break, which is what a \
                 pasted-in fragment looks like:\n{r}",
                c.id
            );
            assert_eq!(
                r.matches('`').count() % 2,
                0,
                "{}: an unbalanced backtick — the code spans cannot be told from the prose",
                c.id
            );
            // Even segments are outside the spans; odd ones are the spans themselves.
            let prose = r.split('`').step_by(2).collect::<Vec<_>>().join(" ");
            for token in ["vec!", ": None", ": Some", "::", "->", "=>"] {
                assert!(
                    !prose.contains(token),
                    "{}: `{token}` is Rust, and it is in the rationale outside a code \
                     span:\n{prose}",
                    c.id
                );
            }
        }
    }

    fn check<'a>(all: &'a [Check], id: &str) -> &'a Check {
        all.iter().find(|c| c.id == id).expect(id)
    }

    // ── #676: a file that does not parse ────────────────────────────────────────

    /// A corpus whose class declares a property its instances do not carry.
    ///
    /// `schema` is the whole class file, so an arm can hand over a sound one or one with a
    /// typo in it and change *nothing else*. The instance defect is identical either way,
    /// which is what makes the pair a measurement rather than two fixtures.
    fn repo_with_a_declared_property(schema: &str) -> TempDir {
        let tmp = TempDir::new().unwrap();
        let corpus = tmp.path().join(".yidam/corpus");
        let class = corpus.join("gage");
        fs::create_dir_all(&class).unwrap();
        fs::write(corpus.join("gage.ont.yml"), schema).unwrap();
        for (name, other) in [
            ("canyon-outlet", "valley-bridge"),
            ("valley-bridge", "canyon-outlet"),
        ] {
            fs::write(
                class.join(format!("{name}.yml")),
                format!(
                    "class: gage\nlabel: {name}\ndescription: A gage.\nlinks:\n  \
                     - target: {other}.yml\n    relationship: refines\n"
                ),
            )
            .unwrap();
        }
        tmp
    }

    /// Declares one property, so an instance without it is a finding.
    const SOUND_SCHEMA: &str =
        "class: gage\nlabel: Gage\nproperties:\n  - name: parameter\n    type: string\n";
    /// The same file, with one unclosed quote in `label:`. Nothing else differs.
    const BROKEN_SCHEMA: &str =
        "class: gage\nlabel: \"Gage\nproperties:\n  - name: parameter\n    type: string\n";

    /// **The controlled pair from #676, and the arm that reported nothing at all.**
    ///
    /// A one-character typo in a class file dropped every declared property, which switched
    /// off each check that reads them — `missing-property`, `undeclared-property`,
    /// `property-type`, `edge-target-class`, `unlicensed-edge` — and left `lint` printing
    /// `0 finding(s), no errors` over a corpus carrying the defect the sound arm reports. A
    /// false negative in a gate, produced by a typo, and nothing in the report could say it
    /// had happened.
    ///
    /// The assertion is deliberately about the *dependent* check rather than about the parse:
    /// a check that grepped the bytes for a broken quote would satisfy half this test while
    /// reading nothing, so both arms are measured through `missing-property`.
    #[test]
    fn a_class_file_that_does_not_parse_gates_instead_of_declaring_nothing() {
        let sound = repo_with_a_declared_property(SOUND_SCHEMA);
        let all = run_checks(sound.path(), &Options::default());
        assert_eq!(
            check(&all, "missing-property").violations.len(),
            2,
            "the sound arm must have a finding to lose"
        );
        assert!(check(&all, "malformed-yaml").passed());

        let broken = repo_with_a_declared_property(BROKEN_SCHEMA);
        let all = run_checks(broken.path(), &Options::default());
        let c = check(&all, "malformed-yaml");
        assert_eq!(c.violations.len(), 1, "{:?}", c.violations);
        assert!(
            c.violations[0].node.ends_with("gage.ont.yml"),
            "{}",
            c.violations[0].node
        );
        // What the unreadable schema actually cost, stated rather than inferred: the class
        // declares nothing the tool can see, so the check that reads the declaration has
        // nothing to report and is right not to.
        assert!(check(&all, "missing-property").passed());
        // And the whole point — this run used to exit 0.
        assert!(errors(&all) > 0, "a schema nobody can read must gate");
    }

    /// **The instance arm: one finding, and the rest of the report stays quiet about it.**
    ///
    /// One unclosed quote used to produce eight findings across six checks, opening with
    /// `missing-class` against a file whose first line is a `class:` field. Every one of them
    /// described the empty record `serde_yaml` returned rather than the file. Adding a ninth
    /// finding and leaving the eight would have buried the only one worth reading.
    ///
    /// The prose carries a near-miss evidence tag, and that is the load-bearing part of the
    /// fixture rather than decoration. `claim-tag-malformed` reads the *bytes*, so it is the
    /// one check with something to say about a file the parser rejected — and it reports
    /// against `alpha.yml:3`. The sound arm pins that it fires at all; without it this case
    /// would pass against a suppression that never handled a finding naming a line.
    #[test]
    fn a_node_that_does_not_parse_gets_one_finding_and_no_others() {
        let rel = ".yidam/corpus/reach/alpha.yml";
        let tagged = |label: &str| {
            format!("class: reach\nlabel: {label}\ndescription: Settled [verified — Pearl 2009].\n")
        };

        let sound = clean_repo();
        fs::write(sound.path().join(rel), tagged("Alpha")).unwrap();
        let tag = check(
            &run_checks(sound.path(), &Options::default()),
            "claim-tag-malformed",
        )
        .violations
        .iter()
        .map(|v| v.node.clone())
        .collect::<Vec<_>>();
        assert_eq!(tag, vec![format!("{rel}:3")], "the finding this suppresses");

        // The same file with one unclosed quote in `label:`.
        let tmp = clean_repo();
        fs::write(tmp.path().join(rel), tagged("\"Alpha")).unwrap();
        let all = run_checks(tmp.path(), &Options::default());

        let c = check(&all, "malformed-yaml");
        assert_eq!(c.violations.len(), 1, "{:?}", c.violations);
        assert_eq!(c.violations[0].node, rel);
        // The parser's own reason, which is what makes the finding actionable: it names
        // line 2, column 8, where the quote was opened.
        assert!(
            c.violations[0].detail.contains("line 2, column 8"),
            "{}",
            c.violations[0].detail
        );

        // `starts_with` and deliberately not `file_of`: an assertion written through the
        // function under test agrees with it by construction, and a `path:line` finding
        // slipping past the suppression is exactly what it would then fail to see.
        let elsewhere: Vec<(&str, &str)> = all
            .iter()
            .filter(|c| c.id != checks::MALFORMED_YAML.id)
            .flat_map(|c| c.violations.iter().map(move |v| (c.id, v.node.as_str())))
            .filter(|(_, node)| node.starts_with(rel))
            .collect();
        assert!(
            elsewhere.is_empty(),
            "a file nobody could read is described by these too: {elsewhere:?}"
        );
    }

    /// The suppression is about one file, not about the run.
    ///
    /// The guard on the case above: a filter that reached one finding too far would make an
    /// unreadable node into a way of quieting the gate about everything beside it, which is
    /// the defect #676 reports rather than a fix for it.
    #[test]
    fn a_neighbour_that_does_not_parse_does_not_quiet_the_findings_about_a_file_that_does() {
        let tmp = clean_repo();
        fs::write(
            tmp.path().join(".yidam/corpus/reach/alpha.yml"),
            "class: reach\nlabel: \"Alpha\n",
        )
        .unwrap();
        // A real, unrelated defect on a file that parses perfectly.
        fs::write(
            tmp.path().join(".yidam/corpus/reach/beta.yml"),
            "class: reach\nlabel: Beta\ndescription: B.\nlinks:\n  \
             - target: nowhere.yml\n    relationship: refines\n",
        )
        .unwrap();

        let all = run_checks(tmp.path(), &Options::default());
        let dangling = check(&all, "dangling-edge");
        assert_eq!(dangling.violations.len(), 1, "{:?}", dangling.violations);
        assert!(dangling.violations[0].node.ends_with("beta.yml"));
    }

    /// **The catalog arm: an entry's own TTL, lost to one unclosed quote, now reported.**
    ///
    /// The measured case from #1056. The entry declares a 30-day TTL and `obtained: false`,
    /// and one unclosed quote turns both into a `Frontmatter::default()` — so the entry reads
    /// as obtained, governed by nothing, and cited by nothing, which is the state a corpus
    /// carried for its whole history with nothing able to say so. `catalog-artifact-malformed`
    /// cannot reach it: an entry whose header did not parse declares no `artifacts:`.
    ///
    /// The sound arm is what makes this a regression test rather than a tautology — without it
    /// the case would pass against a TTL check that never fired on the fixture at all.
    #[test]
    fn a_catalog_entry_that_does_not_parse_gets_one_finding_and_no_others() {
        let rel = ".yidam/catalog/gauge-feed.md";
        let header = |ttl: &str| {
            format!("---\nobtained: false\nttl_days: {ttl}\nretrieved: 2001-01-01\n---\nBody.\n")
        };

        let sound = clean_repo();
        fs::create_dir_all(sound.path().join(".yidam/catalog")).unwrap();
        fs::write(sound.path().join(rel), header("30")).unwrap();
        let all = run_checks(sound.path(), &Options::default());
        assert!(check(&all, "malformed-yaml").passed());
        assert!(
            check(&all, "catalog-expired")
                .violations
                .iter()
                .any(|v| v.node.ends_with("gauge-feed.md")),
            "the sound arm must have a finding to lose"
        );

        // The same entry with one unclosed quote in `ttl_days:`.
        let tmp = clean_repo();
        fs::create_dir_all(tmp.path().join(".yidam/catalog")).unwrap();
        fs::write(tmp.path().join(rel), header("\"30")).unwrap();
        let all = run_checks(tmp.path(), &Options::default());

        let c = check(&all, "malformed-yaml");
        assert_eq!(c.violations.len(), 1, "{:?}", c.violations);
        assert_eq!(c.violations[0].node, rel);
        assert!(errors(&all) > 0, "an entry nobody can read must gate");

        let elsewhere: Vec<(&str, &str)> = all
            .iter()
            .filter(|c| c.id != checks::MALFORMED_YAML.id)
            .flat_map(|c| c.violations.iter().map(move |v| (c.id, v.node.as_str())))
            .filter(|(_, node)| node.starts_with(rel))
            .collect();
        assert!(
            elsewhere.is_empty(),
            "an entry nobody could read is described by these too: {elsewhere:?}"
        );
    }

    /// **The decision arm, and the one where nothing was reported at all.**
    ///
    /// A decision record that governed a phase read as a `Decision` with no `id:` and no
    /// `summary:`. `yidam decisions` then names it by its file stem and summarises it with an
    /// em dash — which is exactly how it renders a record nobody has filled in — and no check
    /// read decisions, so the whole report was silent. This is the finding that was missing.
    #[test]
    fn a_decision_record_that_does_not_parse_is_reported() {
        let rel = ".yidam/decisions/phase-two.yml";

        let sound = clean_repo();
        fs::create_dir_all(sound.path().join(".yidam/decisions")).unwrap();
        fs::write(
            sound.path().join(rel),
            "id: phase-two\nsummary: Narrowed the scope to one watershed.\n",
        )
        .unwrap();
        assert!(check(
            &run_checks(sound.path(), &Options::default()),
            "malformed-yaml"
        )
        .passed());

        let tmp = clean_repo();
        fs::create_dir_all(tmp.path().join(".yidam/decisions")).unwrap();
        fs::write(
            tmp.path().join(rel),
            "id: phase-two\nsummary: \"Narrowed the scope to one watershed.\n",
        )
        .unwrap();
        let all = run_checks(tmp.path(), &Options::default());

        let c = check(&all, "malformed-yaml");
        assert_eq!(c.violations.len(), 1, "{:?}", c.violations);
        assert_eq!(c.violations[0].node, rel);
        assert!(errors(&all) > 0, "a decision nobody can read must gate");
    }

    /// A file with nothing in it has not contradicted anything.
    ///
    /// `yidam_core::yaml` reads no bytes as the absent value rather than as a failure, and this pins
    /// that: `missing-class` and its siblings already describe an empty file correctly, and
    /// reporting it as unparseable would additionally suppress them. It is also what keeps
    /// `Overlay::read`'s unreadable-file-as-`""` out of this check's scope.
    #[test]
    fn an_empty_node_file_is_described_by_the_ordinary_checks_and_not_by_this_one() {
        let tmp = clean_repo();
        fs::write(tmp.path().join(".yidam/corpus/reach/alpha.yml"), "").unwrap();
        let all = run_checks(tmp.path(), &Options::default());
        assert!(check(&all, "malformed-yaml").passed());
        assert!(check(&all, "missing-class")
            .violations
            .iter()
            .any(|v| v.node.ends_with("alpha.yml")));
    }

    /// A file with one link that goes nowhere, at `rel` under the repo.
    fn broken_link_at(root: &Path, rel: &str) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, "See [the thing](./nowhere.md).\n").unwrap();
    }

    fn declare(root: &Path, body: &str) {
        fs::create_dir_all(root.join(".yidam")).unwrap();
        fs::write(root.join(crate::authorship::MANIFEST), body).unwrap();
    }

    /// The measured case: a directory whose own README says it is a frozen copy of an
    /// upstream project. The link is broken, it is real, and it is not this repo's to fix.
    #[test]
    fn a_broken_link_in_an_imported_region_is_reported_but_does_not_gate() {
        let tmp = clean_repo();
        broken_link_at(tmp.path(), "docs/reference/upstream/notes.md");
        declare(
            tmp.path(),
            "imported:\n  - path: docs/reference/upstream/\n    from: acme/gis at the fork point\n",
        );
        let all = run_checks(tmp.path(), &Options::default());
        assert!(check(&all, "broken-prose-link").passed());

        let scoped = check(&all, "unauthored-prose-link");
        assert_eq!(scoped.violations.len(), 1);
        assert_eq!(scoped.severity, Severity::Info);
        let detail = &scoped.violations[0].detail;
        assert!(detail.contains("acme/gis at the fork point"), "{detail}");
        assert!(detail.contains("falsify"), "{detail}");
        assert_eq!(errors(&all), 0);
    }

    /// A declared region is not a blanket finding: only links that actually fail to
    /// resolve are reported, exactly as in authored material.
    #[test]
    fn a_resolving_link_in_a_declared_region_is_not_a_finding() {
        let tmp = clean_repo();
        let dir = tmp.path().join("docs/reference/upstream");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("target.md"), "# There\n").unwrap();
        fs::write(dir.join("notes.md"), "See [there](./target.md).\n").unwrap();
        declare(
            tmp.path(),
            "imported:\n  - path: docs/reference/upstream/\n    from: acme/gis\n",
        );
        let all = run_checks(tmp.path(), &Options::default());
        assert!(check(&all, "unauthored-prose-link").passed());
    }

    /// The mutation. Delete the declaration and the same link is an error that gates —
    /// which is what makes the declaration, rather than the path, the thing doing the work.
    #[test]
    fn without_the_declaration_the_same_link_gates() {
        let tmp = clean_repo();
        broken_link_at(tmp.path(), "docs/reference/upstream/notes.md");
        let all = run_checks(tmp.path(), &Options::default());
        assert_eq!(check(&all, "broken-prose-link").violations.len(), 1);
        assert!(check(&all, "unauthored-prose-link").passed());
        assert_eq!(errors(&all), 1);
    }

    /// `generated` names the generator, so the finding arrives addressed to it.
    #[test]
    fn a_generated_region_reports_against_the_generator() {
        let tmp = clean_repo();
        broken_link_at(tmp.path(), ".yidam/reports/coverage.md");
        declare(
            tmp.path(),
            "generated:\n  - path: .yidam/reports/\n    by: yidam report\n",
        );
        let all = run_checks(tmp.path(), &Options::default());
        assert!(check(&all, "broken-prose-link").passed());
        let detail = &check(&all, "unauthored-prose-link").violations[0].detail;
        assert!(detail.contains("yidam report"), "{detail}");
        assert!(detail.contains("the generator's"), "{detail}");
    }

    // ── #1068: decision-uncited and source-unregistered, through the driver ───────

    /// The paths the prose walk resolves links to and the paths decisions load from have to
    /// agree for any link to count. Only a real tree exercises that.
    #[test]
    fn a_decision_is_cited_by_prose_and_supersedes_but_not_by_the_generated_log() {
        let tmp = clean_repo();
        let dir = tmp.path().join(".yidam/decisions");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("a.yml"), "id: a\nsummary: A.\n").unwrap();
        fs::write(dir.join("b.yml"), "id: b\nsummary: B.\n").unwrap();
        fs::write(dir.join("c.yml"), "id: c\nsummary: C.\nsupersedes: b\n").unwrap();
        fs::write(
            dir.join("README.md"),
            "# Decisions\n\n<!-- REGEN: yidam decisions-log -->\n\
             | [a](a.yml) | A. |\n| [b](b.yml) | B. |\n| [c](c.yml) | C. |\n<!-- /REGEN -->\n",
        )
        .unwrap();
        fs::create_dir_all(tmp.path().join("docs")).unwrap();
        fs::write(
            tmp.path().join("docs/why.md"),
            "See [the choice](../.yidam/decisions/a.yml).\n",
        )
        .unwrap();
        let all = run_checks(tmp.path(), &Options::default());
        let found: Vec<&str> = check(&all, "decision-uncited")
            .violations
            .iter()
            .map(|v| v.node.as_str())
            .collect();
        assert_eq!(found, vec![".yidam/decisions/c.yml"]);
    }

    /// Code git tracks cites a record. Vendored prose, a generated directory, and a file git
    /// does not track outside the prose walk, do not.
    ///
    /// The corpus is a directory inside a larger checkout, as every corpus under `examples/`
    /// is: `ls-files` names paths from the repository's top unless asked not to, and a path
    /// read from the wrong base reads as empty.
    #[test]
    fn a_decision_named_in_tracked_code_is_cited_from_inside_a_larger_checkout() {
        let tmp = clean_repo();
        let root = tmp.path().join("corpus");
        fs::create_dir_all(&root).unwrap();
        fs::rename(tmp.path().join(".yidam"), root.join(".yidam")).unwrap();
        let dir = root.join(".yidam/decisions");
        fs::create_dir_all(&dir).unwrap();
        for id in ["a", "b", "c", "d"] {
            fs::write(dir.join(format!("{id}.yml")), format!("id: {id}\n")).unwrap();
        }
        let write = |rel: &str, body: &str| {
            let p = root.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, body).unwrap();
        };
        write(
            "crates/x/README.md",
            "Implements [it](../../.yidam/decisions/a.yml).\n",
        );
        write(".yidam/.vendor/prelude/x.md", "See decisions/b.\n");
        write(
            ".yidam/authorship.yml",
            "generated:\n  - path: web/data/\n    by: yidam export\n",
        );
        write("web/data/index.json", "{\"why\": \"decisions/d.yml\"}\n");
        crate::git::fixture::init(tmp.path());
        // `-f`, so what the fixture tracks does not depend on a global ignore file: one that
        // ignored this directory would hide it, and the region would never be asked about.
        crate::git::fixture::git(tmp.path(), &["add", "-A", "-f"]);
        write("notes.md", "See decisions/c.\n");

        let all = run_checks(&root, &Options::default());
        let found: Vec<&str> = check(&all, "decision-uncited")
            .violations
            .iter()
            .map(|v| v.node.as_str())
            .collect();
        assert_eq!(
            found,
            vec![
                ".yidam/decisions/b.yml",
                ".yidam/decisions/c.yml",
                ".yidam/decisions/d.yml"
            ]
        );
    }

    #[test]
    fn a_url_no_location_covers_is_reported_at_its_line_in_the_node() {
        let tmp = clean_repo();
        let catalog = tmp.path().join(".yidam/catalog");
        fs::create_dir_all(&catalog).unwrap();
        fs::write(
            catalog.join("census.md"),
            "---\ntitle: Census\nlocation:\n  - kind: url\n    value: https://census.gov/data\n---\n",
        )
        .unwrap();
        fs::write(
            tmp.path().join(".yidam/corpus/reach/gamma.yml"),
            "class: reach\nlabel: Gamma\ndescription: >-\n  From https://census.gov/data/x.csv\n  \
             and https://example.org/y.\n",
        )
        .unwrap();
        let all = run_checks(tmp.path(), &Options::default());
        let c = check(&all, "source-unregistered");
        let found: Vec<&str> = c.violations.iter().map(|v| v.node.as_str()).collect();
        assert_eq!(found, vec![".yidam/corpus/reach/gamma.yml:5"]);
        assert!(c.violations[0].detail.contains("https://example.org/y`"));
    }

    /// The escape hatch, and the only kind that produces silence.
    #[test]
    fn an_excluded_region_is_not_read_at_all() {
        let tmp = clean_repo();
        broken_link_at(tmp.path(), "docs/scratch/notes.md");
        declare(
            tmp.path(),
            "excluded:\n  - path: docs/scratch/\n    why: working notes\n",
        );
        let all = run_checks(tmp.path(), &Options::default());
        assert!(check(&all, "broken-prose-link").passed());
        assert!(check(&all, "unauthored-prose-link").passed());
    }

    /// The special case became an instance: no manifest, same treatment.
    #[test]
    fn the_vendored_prelude_needs_no_declaration() {
        let tmp = clean_repo();
        broken_link_at(tmp.path(), ".yidam/.vendor/prelude/GRAPH.md");
        let all = run_checks(tmp.path(), &Options::default());
        assert!(check(&all, "broken-prose-link").passed());
        assert_eq!(check(&all, "unauthored-prose-link").violations.len(), 1);
    }

    /// #1483: a dependency `tonpa` unpacked here is a build product, and its relative links
    /// resolve in the sibling it was copied from. Six pinned corpora gave 4017 errors, all of
    /// them this. Not even reported at info: none of them is broken upstream either. The
    /// `.md` beside the copies is the control — it is not inside one, so it is still read.
    #[test]
    fn an_unpacked_dependency_needs_no_declaration_and_is_not_read() {
        let tmp = clean_repo();
        broken_link_at(tmp.path(), ".yidam/tonpa/sibling/corpus/decisions/a.md");
        broken_link_at(tmp.path(), ".yidam/tonpa/notes.md");
        let all = run_checks(tmp.path(), &Options::default());
        let found: Vec<&str> = check(&all, "broken-prose-link")
            .violations
            .iter()
            .map(|v| v.node.as_str())
            .collect();
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(found[0].starts_with(".yidam/tonpa/notes.md"), "{found:?}");
        assert!(check(&all, "unauthored-prose-link").passed());
    }

    // ── #577: the artifact's links into the corpus ──────────────────────────────

    /// `clean_repo` with an artifact beside it: `crates/**` declared the object, and a crate
    /// whose README links the corpus through `link`. Staged, because the artifact is the
    /// tracked set.
    fn coupled_repo(link: &str) -> TempDir {
        let tmp = clean_repo();
        let root = tmp.path();
        crate::git::fixture::init(root);
        crate::git::fixture::write(
            root,
            ".yidam/config.toml",
            "[object]\npaths = [\"crates/**\"]\n",
        );
        crate::git::fixture::write(
            root,
            "crates/reach/README.md",
            &format!("Reads [{link}]({link}).\n"),
        );
        crate::git::fixture::git(root, &["add", "-A"]);
        tmp
    }

    #[test]
    fn an_artifact_link_to_a_node_that_exists_is_not_a_finding() {
        let tmp = coupled_repo("../../.yidam/corpus/reach/alpha.yml");
        let all = run_checks(tmp.path(), &Options::default());
        assert!(check(&all, "broken-object-link").passed());
    }

    /// The case #577 was measured on: a node the artifact cites is removed, and the citation
    /// goes dead in a file the prose walk never reads.
    #[test]
    fn an_artifact_link_to_a_missing_node_warns_at_the_citing_line() {
        let tmp = coupled_repo("../../.yidam/corpus/reach/gone.yml");
        let all = run_checks(tmp.path(), &Options::default());
        let c = check(&all, "broken-object-link");
        assert_eq!(c.severity, Severity::Warn);
        assert_eq!(c.violations.len(), 1, "{:?}", c.violations);
        assert_eq!(c.violations[0].node, "crates/reach/README.md:1");
        assert!(check(&all, "broken-prose-link").passed());
        assert_eq!(errors(&all), 0);
    }

    /// The mutation: the same tree with no object declared has one register, and the README
    /// is not read.
    #[test]
    fn without_an_object_declared_the_same_link_is_not_read() {
        let tmp = coupled_repo("../../.yidam/corpus/reach/gone.yml");
        crate::git::fixture::write(tmp.path(), ".yidam/config.toml", "");
        let all = run_checks(tmp.path(), &Options::default());
        assert!(check(&all, "broken-object-link").passed());
    }

    /// `docs/` is an object path in one derived corpus and a prose path everywhere. A dead
    /// link there is `broken-prose-link`'s, and only its.
    #[test]
    fn a_file_the_prose_walk_reads_is_judged_once() {
        let tmp = coupled_repo("../../.yidam/corpus/reach/alpha.yml");
        let root = tmp.path();
        crate::git::fixture::write(
            root,
            ".yidam/config.toml",
            "[object]\npaths = [\"crates/**\", \"docs/**\"]\n",
        );
        crate::git::fixture::write(
            root,
            "docs/guide.md",
            "[gone](../.yidam/corpus/reach/gone.yml)\n",
        );
        crate::git::fixture::git(root, &["add", "-A"]);
        let all = run_checks(root, &Options::default());
        assert_eq!(check(&all, "broken-prose-link").violations.len(), 1);
        assert!(check(&all, "broken-object-link").passed());
    }

    /// A line-naming citation from the artifact is held by the line-citation checks, which
    /// is the DoD's "verified or refused at authoring time". `alpha.yml` has six lines.
    #[test]
    fn a_line_citation_from_the_artifact_is_verified() {
        let tmp = coupled_repo("../../.yidam/corpus/reach/alpha.yml#L40");
        let all = run_checks(tmp.path(), &Options::default());
        let dead = check(&all, "dead-line-citation");
        assert_eq!(dead.violations.len(), 1, "{:?}", dead.violations);
        assert_eq!(dead.violations[0].node, "crates/reach/README.md:1");
        assert!(check(&all, "broken-object-link").passed());
    }

    #[test]
    fn a_projected_corpus_is_not_read_for_object_links() {
        let tmp = coupled_repo("../../.yidam/corpus/reach/gone.yml");
        let root = tmp.path();
        crate::git::fixture::write(
            root,
            crate::kuten::DECISION_PATH,
            "kuten: mirror\nrevision: 1\n",
        );
        crate::git::fixture::write(
            root,
            ".yidam/.vendor/prelude/kuten/mirror/kuten.yml",
            "kuten: mirror\nrevision: 1\nobject:\n  direction: projected\n",
        );
        let all = run_checks(root, &Options::default());
        assert!(check(&all, "broken-object-link").passed());
    }

    #[test]
    fn a_declaration_that_matches_nothing_is_reported_and_does_not_gate() {
        let tmp = clean_repo();
        declare(
            tmp.path(),
            "imported:\n  - path: docs/reference/gone/\n    from: acme/gis\n",
        );
        let all = run_checks(tmp.path(), &Options::default());
        let stale = check(&all, "authorship-region-stale");
        assert_eq!(stale.violations.len(), 1);
        assert_eq!(stale.severity, Severity::Warn);
        // The manifest is the offending file, so an editor squiggles the entry itself.
        assert_eq!(stale.violations[0].node, crate::authorship::MANIFEST);
        assert_eq!(errors(&all), 0);
    }

    /// A manifest that exists and cannot be read must be reported as that, not absorbed
    /// into the flood of findings it was written to scope.
    #[test]
    fn an_unreadable_manifest_fails_the_command() {
        let tmp = clean_repo();
        declare(
            tmp.path(),
            "imported:\n  - path: docs/x\n    from: a\n    why: b\n",
        );
        assert!(crate::authorship::Authorship::load(tmp.path()).is_err());
        // …while the checks themselves keep answering, for the editor's sake. Compared
        // against a repository whose manifest reads, so the number is derived rather than
        // written: the literal here was 46 and said nothing about the manifest.
        let all = run_checks(tmp.path(), &Options::default());
        let sound = clean_repo();
        assert_eq!(
            all.len(),
            run_checks(sound.path(), &Options::default()).len()
        );
    }

    /// A class declaring an implementation, and a `crates/` tree that may or may not hold it.
    fn with_implementation(root: &Path, declares: &str, defines: Option<&str>) {
        fs::write(
            root.join(".yidam/corpus/reach.ont.yml"),
            format!("class: reach\nimplemented_by: {declares}\n"),
        )
        .unwrap();
        if let Some(ty) = defines {
            let src = root.join("crates/domain/src");
            fs::create_dir_all(&src).unwrap();
            fs::write(src.join("lib.rs"), format!("pub struct {ty};\n")).unwrap();
        }
    }

    /// The half a unit test cannot see: `run_checks` must actually walk `crates/`. The check
    /// itself is pure and takes its index in, so it passes happily against an index nothing
    /// ever filled — which is what an unwired walk produces and what a green unit suite
    /// would keep reporting.
    #[test]
    fn a_declared_implementation_is_resolved_against_the_tree_on_disk() {
        let tmp = clean_repo();
        with_implementation(tmp.path(), "Reach", Some("Reach"));
        let all = run_checks(tmp.path(), &Options::default());
        assert!(
            check(&all, "unimplemented-class").passed(),
            "the type is on disk; a walk that read nothing would report it missing"
        );
        assert_eq!(errors(&all), 0, "{all:#?}");
    }

    #[test]
    fn a_declared_implementation_the_tree_lacks_gates_the_run() {
        let tmp = clean_repo();
        with_implementation(tmp.path(), "Reach", Some("SomethingElse"));
        let all = run_checks(tmp.path(), &Options::default());
        let c = check(&all, "unimplemented-class");
        assert_eq!(c.violations.len(), 1, "{:#?}", c.violations);
        assert_eq!(c.violations[0].node, ".yidam/corpus/reach.ont.yml");
        assert_eq!(errors(&all), 1, "the class contract is contradicted");
    }

    /// `target/` holds tens of thousands of generated files in a built repository, including
    /// the sources of every dependency. Resolving a class against one would let a corpus
    /// claim an implementation it does not have.
    #[test]
    fn a_type_in_a_build_directory_is_not_an_implementation() {
        let tmp = clean_repo();
        with_implementation(tmp.path(), "Reach", None);
        let dir = tmp.path().join("crates/target/debug/build/dep/src");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("lib.rs"), "pub struct Reach;\n").unwrap();
        assert!(
            !check(
                &run_checks(tmp.path(), &Options::default()),
                "unimplemented-class"
            )
            .passed(),
            "a build artifact is not this repository's implementation"
        );
    }

    /// The measured default, at the wiring level: no class declares the field, so the walk
    /// never happens and nothing is reported — which is every corpus that predates it.
    #[test]
    fn a_corpus_that_declares_no_implementation_reads_no_code() {
        let tmp = clean_repo();
        let src = tmp.path().join("crates/domain/src");
        fs::create_dir_all(&src).unwrap();
        fs::write(src.join("lib.rs"), "pub struct Unrelated;\n").unwrap();
        assert!(
            check(
                &run_checks(tmp.path(), &Options::default()),
                "unimplemented-class"
            )
            .passed(),
            "silence is not a contract; 129 of 157 measured classes name no type"
        );
    }

    /// The four citation checks are registered, and reach the reporting path a unit test
    /// cannot see. The unit tests in `citations` prove each one decides correctly; this
    /// proves `run_checks` actually calls them — the half that fails silently, because a
    /// check nobody runs looks exactly like a check that found nothing.
    #[test]
    fn an_unresolvable_citation_gates() {
        let tmp = clean_repo();
        fs::write(
            tmp.path().join(".yidam/corpus/reach/alpha.yml"),
            "class: reach\nlabel: A\ndescription: A.\ncites:\n  - package: nowhere\n    \
             node: concept/x\n    span: y\n",
        )
        .unwrap();
        let all = run_checks(tmp.path(), &Options::default());
        let cite = all
            .iter()
            .find(|c| c.id == "external-citation-unresolved")
            .expect("registered");
        assert_eq!(cite.violations.len(), 1);
        assert!(errors(&all) > 0, "an unresolvable citation must gate");
    }

    #[test]
    fn a_dangling_edge_is_an_error() {
        let tmp = clean_repo();
        fs::write(
            tmp.path().join(".yidam/corpus/reach/alpha.yml"),
            "class: reach\nlabel: A\ndescription: A.\nlinks:\n  - target: nowhere.yml\n",
        )
        .unwrap();
        let all = run_checks(tmp.path(), &Options::default());
        assert!(errors(&all) > 0);
    }

    #[test]
    fn blessing_then_running_again_is_clean() {
        let tmp = clean_repo();
        fs::write(
            tmp.path().join(".yidam/corpus/reach/alpha.yml"),
            "class: reach\nlabel: A\ndescription: A.\nlinks:\n  - target: nowhere.yml\n",
        )
        .unwrap();
        let all = run_checks(tmp.path(), &Options::default());
        assert!(errors(&all) > 0);

        baseline::Baseline::from_checks(&all, &super::baseline::Baseline::default(), "", &[])
            .write(tmp.path())
            .unwrap();
        let again = run_checks(tmp.path(), &Options::default());
        let loaded = baseline::Baseline::load(tmp.path()).unwrap();
        assert!(baseline::diff(&again, &loaded, &[], &unasked(&again)).is_clean());
    }

    /// The gap #1114 names, end to end through the roster: bless with `--commits`, so the
    /// commit check's finding is recorded, then lint without it. The entry is carried, the
    /// gate is clean, and a blessing without the flag keeps it.
    #[test]
    fn an_entry_blessed_with_commits_is_carried_without_them() {
        let tmp = clean_repo();
        let with_commits = Options {
            commits: true,
            ..Options::default()
        };
        let mut all = run_checks(tmp.path(), &with_commits);
        let verb = all
            .iter_mut()
            .find(|c| c.id == "unrecognized-verb")
            .expect("asked for");
        // Planted rather than committed: what is under test is the accounting, not the
        // vocabulary, and an error-severity finding is an error-severity finding.
        verb.violations.push(super::model::Violation::new(
            "deadbeef",
            "frobnicate: a verb",
        ));
        verb.severity = Severity::Error;
        let previous = baseline::Baseline::default();
        let blessed = baseline::Baseline::from_checks(&all, &previous, "", &unasked(&all));
        assert!(blessed.violations.contains_key("unrecognized-verb"));

        let without = run_checks(tmp.path(), &Options::default());
        let d = baseline::diff(&without, &blessed, &[], &unasked(&without));
        assert!(d.is_clean(), "{d:?}");
        assert_eq!(
            d.carried,
            vec![("unrecognized-verb".into(), "deadbeef".into())]
        );

        let reblessed = baseline::Baseline::from_checks(&without, &blessed, "", &unasked(&without));
        assert_eq!(
            reblessed.violations.get("unrecognized-verb"),
            blessed.violations.get("unrecognized-verb"),
            "a blessing without the flag carries what the flagged one recorded"
        );
    }

    #[test]
    fn fixing_a_baselined_violation_makes_the_baseline_stale() {
        let tmp = clean_repo();
        let broken = tmp.path().join(".yidam/corpus/reach/alpha.yml");
        fs::write(
            &broken,
            "class: reach\nlabel: A\ndescription: A.\nlinks:\n  - target: nowhere.yml\n",
        )
        .unwrap();
        let all = run_checks(tmp.path(), &Options::default());
        baseline::Baseline::from_checks(&all, &super::baseline::Baseline::default(), "", &[])
            .write(tmp.path())
            .unwrap();

        // Repair it.
        fs::write(
            &broken,
            "class: reach\nlabel: A\ndescription: A.\nlinks:\n  - target: beta.yml\n",
        )
        .unwrap();
        let after = run_checks(tmp.path(), &Options::default());
        let loaded = baseline::Baseline::load(tmp.path()).unwrap();
        let d = baseline::diff(&after, &loaded, &[], &unasked(&after));
        assert!(!d.resolved.is_empty(), "the fix must show as stale");
        assert!(!d.is_clean());
    }

    /// The report the language server sends reads the baseline's argument, as `lint` does.
    /// It built its diff without it and reported `passed` on a baseline `lint` fails (#1613).
    #[test]
    fn the_editor_report_fails_an_expiry_no_record_argues() {
        let tmp = clean_repo();
        fs::write(
            baseline::path(tmp.path()),
            "expire_after: 5\nexpire_record: no-such-decision\nentries: []\n",
        )
        .unwrap();
        let all = run_checks(tmp.path(), &Options::default());
        assert!(!build_report(tmp.path(), &all).unwrap().gate.passed);

        fs::write(baseline::path(tmp.path()), "entries: [unclosed\n").unwrap();
        assert!(build_report(tmp.path(), &all).is_err());
    }

    /// `--warn` says it always exits 0; an unreadable baseline used to fail it (#1623).
    #[test]
    fn warn_only_does_not_read_the_baseline() {
        let tmp = clean_repo();
        fs::write(baseline::path(tmp.path()), "entries: [unclosed\n").unwrap();
        let warn = Options {
            warn_only: true,
            ..Options::default()
        };
        assert!(lint(Some(tmp.path()), warn).is_ok());
        // The gate still refuses the same baseline, so the test is not vacuous.
        assert!(lint(Some(tmp.path()), Options::default()).is_err());
    }

    /// `--warn --format json` reports over a baseline it cannot read, as if it were empty,
    /// and says so; without `--warn` the JSON route still refuses it (#1651).
    #[test]
    fn the_warn_json_route_reports_over_an_unreadable_baseline() {
        let tmp = clean_repo();
        let root = tmp.path();
        // One gating finding, so "as if empty" has something to be wrong about.
        fs::write(
            root.join(".yidam/corpus/reach/gamma.yml"),
            "class: reach\nlabel: G\ndescription: G.\nlinks:\n  - target: gone.yml\n    relationship: refines\n",
        )
        .unwrap();
        let all = run_checks(root, &Options::default());
        let value = |r: &json::LintReport| serde_json::to_value(r).unwrap();

        let (none, _) = gated_report(root, &all, true).unwrap();
        let none = value(&none);
        assert!(
            none["gate"]["new_violations"].as_u64().unwrap() > 0,
            "{none:#}"
        );
        assert!(none["gate"].get("baseline_unreadable").is_none());

        fs::write(baseline::path(root), "entries: [unclosed\n").unwrap();
        assert!(gated_report(root, &all, false).is_err());
        let (report, d) = gated_report(root, &all, true).unwrap();
        assert!(!d.is_clean());
        let mut report = value(&report);
        let gate = report["gate"].as_object_mut().unwrap();
        let unreadable = gate.remove("baseline_unreadable").unwrap();
        assert_eq!(unreadable["path"], ".yidam/lint-baseline.yml");
        let reason = unreadable["reason"].as_str().unwrap();
        // Where the unclosed bracket opened.
        assert!(reason.contains("line 1, column 10"), "{reason}");
        assert!(!reason.contains(&*root.to_string_lossy()), "{reason}");
        assert_eq!(gate.remove("passed"), Some(false.into()));
        // Everything else is the report over no baseline at all.
        let mut none = none;
        none["gate"].as_object_mut().unwrap().remove("passed");
        assert_eq!(report, none);

        // A baseline that cannot be read at all takes the same route.
        fs::remove_file(baseline::path(root)).unwrap();
        fs::create_dir(baseline::path(root)).unwrap();
        assert!(gated_report(root, &all, false).is_err());
        let (report, _) = gated_report(root, &all, true).unwrap();
        assert!(!report.gate.passed);
        assert!(report.gate.baseline_unreadable.is_some());
    }

    /// A corpus that passes over an empty baseline still does not pass over one that
    /// could not be read: nothing was compared against the committed baseline (#1651).
    #[test]
    fn an_unreadable_baseline_fails_a_gate_an_empty_one_passes() {
        let tmp = clean_repo();
        let root = tmp.path();
        let all = run_checks(root, &Options::default());

        let (none, d) = gated_report(root, &all, true).unwrap();
        assert!(d.is_clean());
        assert!(none.gate.passed);
        assert!(none.gate.baseline_unreadable.is_none());

        fs::write(baseline::path(root), "entries: [unclosed\n").unwrap();
        let (report, d) = gated_report(root, &all, true).unwrap();
        assert!(d.is_clean());
        assert!(report.gate.baseline_unreadable.is_some());
        assert!(!report.gate.passed);
    }

    /// The path a report names is the one the baseline is read from.
    #[test]
    fn the_relative_baseline_path_is_the_one_read() {
        assert_eq!(
            baseline::path(Path::new("r")),
            Path::new("r").join(baseline::RELATIVE)
        );
    }

    // ── residence time, end to end ────────────────────────────────────────────

    /// A repository with one orphan and a history to age it against.
    ///
    /// `git` for real rather than a stubbed replay: the count comes from the commit graph,
    /// and a test that fabricated it would be asserting the arithmetic rather than the
    /// walk.
    fn repo_with_an_aged_orphan(commits: usize) -> TempDir {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        crate::git::fixture::init(root);
        let git = |args: &[&str]| crate::git::fixture::git(root, args);

        let corpus = root.join(".yidam/corpus/reach");
        fs::create_dir_all(&corpus).unwrap();
        fs::write(root.join(".yidam/corpus/reach.ont.yml"), "class: reach\n").unwrap();
        let cited = "class: reach\nlabel: A\ndescription: A.\nlinks:\n  - target: beta.yml\n    relationship: refines\n";
        fs::write(corpus.join("alpha.yml"), cited).unwrap();
        fs::write(
            corpus.join("beta.yml"),
            "class: reach\nlabel: B\ndescription: B.\nlinks:\n  - target: alpha.yml\n    relationship: refines\n",
        )
        .unwrap();
        // The orphan: it points out, and nothing ever points at it.
        fs::write(
            corpus.join("lonely.yml"),
            "class: reach\nlabel: L\ndescription: L.\nlinks:\n  - target: alpha.yml\n    relationship: refines\n",
        )
        .unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "genesis: corpus"]);

        for i in 1..commits {
            fs::write(corpus.join("alpha.yml"), format!("{cited}# pass {i}\n")).unwrap();
            git(&["add", "-A"]);
            git(&["commit", "-q", "-m", &format!("scope: pass {i}")]);
        }
        tmp
    }

    fn orphan(all: &[Check]) -> &Check {
        check(all, "orphan-in")
    }

    /// The finding carries its clock, and the clock is in commits.
    #[test]
    fn an_orphan_finding_carries_its_residence_time() {
        let tmp = repo_with_an_aged_orphan(6);
        let all = run_checks(tmp.path(), &Options::default());
        let c = orphan(&all);
        let v = c
            .violations
            .iter()
            .find(|v| v.node.ends_with("lonely.yml"))
            .expect("the orphan is reported");
        assert_eq!(v.age.as_ref().map(|a| a.commits), Some(6));
        assert!(v.detail.contains("6 commit(s)"), "{}", v.detail);
    }

    /// The default. Six commits of neglect and the gate stays quiet, because nobody
    /// declared how long is too long.
    #[test]
    fn without_a_declared_threshold_an_aged_orphan_does_not_gate() {
        let tmp = repo_with_an_aged_orphan(6);
        let all = run_checks(tmp.path(), &Options::default());
        let c = orphan(&all);
        assert!(c.violations.iter().all(|v| !c.gates(v)));
        assert_eq!(errors(&all), 0, "{all:#?}");
    }

    /// Declared, and the same corpus now fails — on the finding that has outlived the
    /// number this repository chose for itself.
    #[test]
    fn a_declared_threshold_escalates_the_finding_that_outlived_it() {
        let tmp = repo_with_an_aged_orphan(6);
        fs::write(
            tmp.path().join(".yidam/config.toml"),
            "[lint]\nescalate_after = 5\n",
        )
        .unwrap();
        let all = run_checks(tmp.path(), &Options::default());
        let c = orphan(&all);
        let v = c
            .violations
            .iter()
            .find(|v| v.node.ends_with("lonely.yml"))
            .unwrap();
        assert!(c.gates(v), "6 commits is past the declared 5");
        assert_eq!(c.severity, Severity::Info, "the check itself is unchanged");
        assert_eq!(errors(&all), 1);
    }

    /// A threshold the corpus has not reached leaves the gate exactly where it was.
    #[test]
    fn a_threshold_above_the_finding_leaves_it_alone() {
        let tmp = repo_with_an_aged_orphan(6);
        fs::write(
            tmp.path().join(".yidam/config.toml"),
            "[lint]\nescalate_after = 500\n",
        )
        .unwrap();
        let all = run_checks(tmp.path(), &Options::default());
        assert_eq!(errors(&all), 0, "{all:#?}");
    }

    /// An escalated finding is ordinary inherited debt: blessable, and quiet afterwards.
    /// This is what makes the mechanism usable on a corpus that adopts it mid-life —
    /// the case the sibling issue turns into a generated baseline.
    #[test]
    fn an_escalated_finding_can_be_blessed_like_any_other() {
        let tmp = repo_with_an_aged_orphan(6);
        fs::write(
            tmp.path().join(".yidam/config.toml"),
            "[lint]\nescalate_after = 5\n",
        )
        .unwrap();
        let all = run_checks(tmp.path(), &Options::default());
        let base = super::baseline::Baseline::from_checks(
            &all,
            &super::baseline::Baseline::default(),
            "",
            &[],
        );
        assert_eq!(
            base.violations.get("orphan-in").map(Vec::len),
            Some(1),
            "only the escalated finding is recorded, not its younger siblings"
        );
        assert!(super::baseline::diff(&all, &base, &[], &[]).is_clean());
    }

    /// A config that does not parse must not take the checks down with it. The gate loses
    /// escalation, which fails toward reporting rather than toward failing a build on a
    /// number nobody set.
    #[test]
    fn an_unparseable_config_degrades_to_no_escalation() {
        let tmp = repo_with_an_aged_orphan(6);
        fs::write(
            tmp.path().join(".yidam/config.toml"),
            "[lint\nescalate_after =\n",
        )
        .unwrap();
        let all = run_checks(tmp.path(), &Options::default());

        // Compared against the same repository with a config that parses, rather than against
        // a number written here. The literal was 46 and went stale the next time a check was
        // added — which says nothing about escalation, and is the one thing this test is for.
        let sound = repo_with_an_aged_orphan(6);
        let expected = run_checks(sound.path(), &Options::default()).len();
        assert_eq!(all.len(), expected, "every check still ran");
        assert_eq!(errors(&all), 0);
    }

    /// A corpus that trips a broad set of checks at once.
    ///
    /// The two direction guards below are only as exhaustive as the population they see, and
    /// `repo_with_an_aged_orphan` trips exactly one check — under which a check dating its
    /// findings without declaring it would go unseen, which is the whole thing they are for.
    /// This one is deliberately wrong in several unrelated ways, so that a broad slice of the
    /// report is non-empty and the guards have something to be exhaustive over.
    fn repo_that_trips_many_checks() -> TempDir {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path();
        crate::git::fixture::init(root);
        let git = |args: &[&str]| crate::git::fixture::git(root, args);

        let corpus = root.join(".yidam/corpus/reach");
        fs::create_dir_all(&corpus).unwrap();
        fs::write(
            root.join(".yidam/corpus/reach.ont.yml"),
            "class: reach\nlabel: Reach\ndescription: A reach.\nproperties:\n  - name: depth\n    type: number\n    required: true\n",
        )
        .unwrap();
        // Points at a file that does not exist, and is pointed at by nothing.
        fs::write(
            corpus.join("alpha.yml"),
            "class: reach\nlabel: A\ndescription: A.\nlinks:\n  - target: gone.yml\n    relationship: refines\n",
        )
        .unwrap();
        // No label, no description, no required property, and no links in either direction.
        fs::write(corpus.join("bare.yml"), "class: reach\n").unwrap();
        // A class nothing defines.
        fs::write(
            corpus.join("stray.yml"),
            "class: nowhere\nlabel: S\ndescription: S.\n",
        )
        .unwrap();
        // A name the grammar does not admit.
        fs::write(
            corpus.join("Not A Slug.yml"),
            "class: reach\nlabel: N\ndescription: N.\n",
        )
        .unwrap();
        git(&["add", "-A"]);
        git(&["commit", "-q", "-m", "genesis: corpus"]);
        tmp
    }

    // ── which findings are dated (#774) ───────────────────────────────────────
    //
    // `escalate_after` is documented as a property of findings and reaches one check.
    // Nothing said which, so a derived corpus read the general prose, assumed the shape
    // filling its report was at risk, and declined the mechanism on a danger that did not
    // exist for it. `Check::escalation_eligible` is that population, and these three hold
    // the declaration to what the checks actually do — read off a real run rather than off a
    // list, because a list of eligible checks written here is a list that stops covering the
    // next one without ever going red.

    /// The checks that say they age.
    fn declared_eligible(all: &[Check]) -> std::collections::BTreeSet<&str> {
        all.iter()
            .filter(|c| c.escalation_eligible)
            .map(|c| c.id)
            .collect()
    }

    /// The checks that actually dated a finding on this run.
    fn observed_dating(all: &[Check]) -> std::collections::BTreeSet<&str> {
        all.iter()
            .filter(|c| c.violations.iter().any(|v| v.age.is_some()))
            .map(|c| c.id)
            .collect()
    }

    /// The direction that would be a lie about the gate: a check writing ages without
    /// declaring it escalates findings the report contract says it cannot reach.
    ///
    /// Exhaustive over whatever this corpus trips, which is what makes it worth more than the
    /// pin below — a check that grows a clock next year is caught here without anyone
    /// remembering this file exists, provided the fixture trips it.
    #[test]
    fn no_check_dates_a_finding_without_declaring_itself_eligible() {
        let aged = repo_with_an_aged_orphan(6);
        let broken = repo_that_trips_many_checks();
        let all: Vec<Check> = [aged.path(), broken.path()]
            .into_iter()
            .flat_map(|r| run_checks(r, &Options::default()))
            .collect();
        let undeclared: Vec<&str> = observed_dating(&all)
            .difference(&declared_eligible(&all))
            .copied()
            .collect();
        assert!(
            undeclared.is_empty(),
            "{undeclared:?} attach an age to their findings — so `escalate_after` escalates \
             them — while reporting `escalation_eligible: false`. Call `Check::dated()` where \
             the ages are attached."
        );
    }

    /// The other direction: a check promising a gate it cannot raise. Asked only of the
    /// checks that fired, because a check with no findings this run has dated nothing and
    /// that says nothing about it.
    #[test]
    fn an_eligible_check_that_fired_dated_at_least_one_finding() {
        let aged = repo_with_an_aged_orphan(6);
        let broken = repo_that_trips_many_checks();
        let all: Vec<Check> = [aged.path(), broken.path()]
            .into_iter()
            .flat_map(|r| run_checks(r, &Options::default()))
            .collect();
        let empty_promises: Vec<&str> = all
            .iter()
            .filter(|c| c.escalation_eligible && !c.passed())
            .filter(|c| c.violations.iter().all(|v| v.age.is_none()))
            .map(|c| c.id)
            .collect();
        assert!(
            empty_promises.is_empty(),
            "{empty_promises:?} report `escalation_eligible: true` and dated none of the \
             findings they raised, so no value of `escalate_after` can act on them"
        );
    }

    /// The population itself, pinned — which is the fact #774 says a corpus has no way to
    /// learn.
    ///
    /// A pin rather than a filter: a second dated check is *supposed* to fail this line, and
    /// updating it is how the docs that quote the population get updated with it.
    /// The opening line names the number the checks were handed, and only where a check that
    /// dates its findings ran. A malformed config hands no number, so it names none (#1584).
    #[test]
    fn the_opening_line_names_only_a_threshold_that_can_act() {
        let tmp = repo_with_an_aged_orphan(6);
        assert_eq!(
            escalate_after_line(&run_checks(tmp.path(), &Options::default())),
            None,
            "unset, the report opens with no line"
        );

        fs::write(
            tmp.path().join(".yidam/config.toml"),
            "[lint]\nescalate_after = 5\n",
        )
        .unwrap();
        let mut all = run_checks(tmp.path(), &Options::default());
        assert_eq!(escalate_after(&all), Some(5));
        let line = escalate_after_line(&all).expect("a set threshold over a dated check");
        assert!(line.contains("escalate_after = 5"), "{line}");

        all.retain(|c| !c.escalation_eligible);
        assert_eq!(
            escalate_after_line(&all),
            None,
            "no check this run asked dates its findings, so the line would promise nothing"
        );

        fs::write(
            tmp.path().join(".yidam/config.toml"),
            "[lint\nescalate_after =\n",
        )
        .unwrap();
        let all = run_checks(tmp.path(), &Options::default());
        assert_eq!(
            escalate_after(&all),
            None,
            "a malformed config armed nothing"
        );
        assert_eq!(escalate_after_line(&all), None);
    }

    #[test]
    fn orphan_in_is_the_whole_escalation_eligible_population() {
        let tmp = repo_with_an_aged_orphan(6);
        let all = run_checks(tmp.path(), &Options::default());
        assert_eq!(
            declared_eligible(&all),
            std::collections::BTreeSet::from(["orphan-in"]),
            "if a check was added or lost here, say so in docs/configuration.md and \
             prelude/GRAPH.md, which both name this set"
        );
    }

    /// The threshold now reaches every check rather than the one that dates, and that must
    /// not widen the gate by a single finding.
    ///
    /// Compared against the same repository unarmed rather than against severities written
    /// here: the interesting claim is that nothing outside the eligible set moved, and a
    /// literal would be asserting today's severities instead.
    #[test]
    fn arming_the_threshold_moves_only_the_eligible_checks() {
        // The broad corpus, not the aged orphan: the claim is about the checks that *cannot*
        // age, so the run has to contain some of them with findings to move.
        let tmp = repo_that_trips_many_checks();
        let severities = |all: &[Check]| -> Vec<(&'static str, Vec<Severity>)> {
            all.iter()
                .map(|c| {
                    (
                        c.id,
                        c.violations.iter().map(|v| c.severity_of(v)).collect(),
                    )
                })
                .collect()
        };

        let quiet = run_checks(tmp.path(), &Options::default());
        let before = severities(&quiet);

        fs::write(
            tmp.path().join(".yidam/config.toml"),
            // 1, so every dated finding in the corpus is past it. Anything that moves under
            // this moves under some threshold.
            "[lint]\nescalate_after = 1\n",
        )
        .unwrap();
        let armed = run_checks(tmp.path(), &Options::default());
        let after = severities(&armed);

        assert_eq!(before.len(), after.len(), "the same checks ran");
        let moved: Vec<&str> = before
            .iter()
            .zip(&after)
            .filter(|((_, b), (_, a))| b != a)
            .map(|((id, _), _)| *id)
            .collect();
        assert_eq!(
            moved,
            vec!["orphan-in"],
            "a threshold handed to a check that dates nothing must be inert"
        );
        assert_eq!(
            moved
                .iter()
                .copied()
                .collect::<std::collections::BTreeSet<_>>(),
            declared_eligible(&armed),
            "what moved is exactly what the report says can move"
        );
    }

    // ── adoption ──────────────────────────────────────────────────────────────

    /// The case this exists for. A repository that has never blessed anything has no
    /// `lint-baseline.yml`, so the ratchet has nothing to ratchet against and reports
    /// clean forever — which is what a measured derived repository did while a third of
    /// its corpus was unreachable.
    #[test]
    fn adoption_writes_a_baseline_where_there_was_none() {
        let tmp = repo_with_an_aged_orphan(2);
        // Give it something that gates.
        fs::write(
            tmp.path().join(".yidam/corpus/reach/broken.yml"),
            "class: reach\nlabel: X\ndescription: X.\nlinks:\n  - target: gone.yml\n    relationship: refines\n",
        )
        .unwrap();
        commit_all(tmp.path(), "establish: a node with a broken edge");

        assert!(!super::baseline::path(tmp.path()).exists());
        lint_at(
            tmp.path(),
            Options {
                init_baseline: true,
                ..Default::default()
            },
        )
        .unwrap();

        let b = super::baseline::Baseline::load(tmp.path()).unwrap();
        assert_eq!(b.violations["dangling-edge"].len(), 1);
        assert!(
            b.violations["dangling-edge"][0].since.is_some(),
            "the entry starts its clock at adoption"
        );
    }

    /// Safe to run unconditionally, which is the whole point — the re-vendor task calls it
    /// without asking whether this repository has ever blessed anything.
    #[test]
    fn adoption_leaves_an_existing_baseline_alone() {
        let tmp = repo_with_an_aged_orphan(2);
        fs::write(
            tmp.path().join(".yidam/corpus/reach/broken.yml"),
            "class: reach\nlabel: X\ndescription: X.\nlinks:\n  - target: gone.yml\n    relationship: refines\n",
        )
        .unwrap();
        commit_all(tmp.path(), "establish: a node with a broken edge");

        let hand_written = super::baseline::Baseline {
            expire_after: Some(42),
            ..Default::default()
        };
        hand_written.write(tmp.path()).unwrap();

        lint_at(
            tmp.path(),
            Options {
                init_baseline: true,
                ..Default::default()
            },
        )
        .unwrap();

        let b = super::baseline::Baseline::load(tmp.path()).unwrap();
        assert_eq!(b.expire_after, Some(42), "untouched");
        assert!(
            b.violations.is_empty(),
            "adoption did not overwrite an existing file: {b:?}"
        );
    }

    /// The gate an adopted baseline installs: quiet on the debt it recorded, loud on the
    /// next thing.
    #[test]
    fn an_adopted_baseline_gates_the_next_violation_and_not_the_inherited_one() {
        let tmp = repo_with_an_aged_orphan(2);
        fs::write(
            tmp.path().join(".yidam/corpus/reach/broken.yml"),
            "class: reach\nlabel: X\ndescription: X.\nlinks:\n  - target: gone.yml\n    relationship: refines\n",
        )
        .unwrap();
        commit_all(tmp.path(), "establish: a node with a broken edge");
        lint_at(
            tmp.path(),
            Options {
                init_baseline: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(
            lint_at(tmp.path(), Options::default()).is_ok(),
            "inherited debt is quiet"
        );

        fs::write(
            tmp.path().join(".yidam/corpus/reach/second.yml"),
            "class: reach\nlabel: Y\ndescription: Y.\nlinks:\n  - target: also-gone.yml\n    relationship: refines\n",
        )
        .unwrap();
        commit_all(tmp.path(), "establish: a second broken edge");
        assert!(
            lint_at(tmp.path(), Options::default()).is_err(),
            "the next one is attributable to the commit that introduced it"
        );
    }

    /// Run `lint` against a directory that is not the process's cwd.
    ///
    /// The whole command — rather than `run_checks` — against a named fixture.
    ///
    /// This used to set the process's working directory and hold a mutex while it did, because
    /// `lint()` resolved the repository itself and the cwd is process-global while the test
    /// runner is threaded. `--root` (#918) means the command can simply be told, so the
    /// serialization and the restore-on-the-way-out are gone with it.
    fn lint_at(root: &Path, opts: Options) -> Result<()> {
        lint(Some(root), opts)
    }

    /// **Every rationale the roster carries, pinned once** (#1634).
    ///
    /// `--format json` emits each check's rationale as `checks[].rationale`, and that text is a
    /// contract consumers read. It used to be pinned by the `reports/basic` lint golden, which
    /// carried all of it verbatim, so a sentence edited here, or a check added, rewrote that
    /// golden although nothing it says about its fixture moved. That golden now carries a
    /// placeholder, and this is where the text is held: read off every entry, asked or not, so
    /// the typechecker-only checks the report golden redacts are held too. That the emitted
    /// rationale is the spec's is [`every_entry_produces_the_check_its_spec_declares`].
    ///
    /// Run with `UPDATE_GOLDENS=1` to rewrite `checks.json` after an intended change.
    #[test]
    fn every_rationale_matches_the_registry_golden() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../sdks/parity/fixtures/reports/checks.json");
        let entries: Vec<serde_json::Value> = ROSTER
            .iter()
            .map(|e| serde_json::json!({ "id": e.spec.id, "rationale": e.spec.rationale }))
            .collect();
        let actual = serde_json::to_string_pretty(&entries).unwrap() + "\n";
        let Err(failure) = crate::golden::check(&path, &actual) else {
            return;
        };
        // The diff shows the lines; the ids name the checks, which a rationale line does not.
        let committed = fs::read_to_string(&path).unwrap_or_default();
        let recorded: Vec<serde_json::Value> = serde_json::from_str(&committed).unwrap_or_default();
        let rationale_of = |rows: &[serde_json::Value], id: &str| -> Option<String> {
            rows.iter()
                .find(|r| r["id"] == id)
                .map(|r| r["rationale"].to_string())
        };
        let ids = |rows: &[serde_json::Value]| -> Vec<String> {
            rows.iter().map(|r| r["id"].to_string()).collect()
        };
        let mut drifted: Vec<String> = ids(&entries)
            .into_iter()
            .chain(ids(&recorded))
            .map(|id| id.trim_matches('"').to_string())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .filter(|id| rationale_of(&entries, id) != rationale_of(&recorded, id))
            .collect();
        if drifted.is_empty() {
            drifted.push("(no rationale differs: the order or the formatting does)".into());
        }
        panic!("\nthe rationale of {drifted:?} drifted.\n{failure}");
    }

    use crate::git::fixture::commit as commit_all;
}
