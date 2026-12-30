//! Corpus analysis for yidam-derived repositories.
//!
//! # What is an API here, and what is not
//!
//! This crate is published so that `yidam` can be installed with `cargo install`. The
//! surface splits in two, and the split is load-bearing rather than incidental (#926):
//!
//! - **The modules below are the API.** [`report`] is the machine-readable contract
//!   (RFC-0016), [`retrieval`] the vocabulary a search answers in, [`policy`] and [`kuten`]
//!   what a repository declares about itself, [`vault`] and [`s3vectors`] its artifacts and
//!   its remote index. They compute and return; none of them writes to stdout.
//! - **The `#[doc(hidden)]` re-exports are the binary's entry points.** They exist because
//!   `main.rs` is a separate compilation unit and cannot reach a private module, not because
//!   anyone should call them. Each one renders a report to stdout in whichever
//!   [`report::Format`] it was handed — that is its whole job — and the gating ones return
//!   [`report::GateFailed`] rather than a value you can inspect.
//!
//! Nothing outside this repository is invited to call the second set, and nothing inside it
//! does either: `main.rs` dispatches to them and twenty-two test files use the first set.
//! They are hidden rather than private because the binary needs them, and documented as
//! hidden rather than left looking like an API because they behave like a program.
//!
//! # They no longer take your process
//!
//! Until #926, thirteen of those commands called `std::process::exit(1)` when their gate
//! failed. They now return [`report::GateFailed`] and the binary owns the exit, so a caller
//! gets its process back. [`report::exit_code`] is the code the binary gives an error.

// No `unwrap` or `expect` in production code without a stated reason (#1631). Each remaining
// site carries `#[expect(clippy::…, reason = "…")]` saying why it cannot be a `?`; a new one
// fails clippy, which is the gate, and a stale one fails it too. Under `cfg(test)` the two
// lints are not denied, so the expectations are unfulfilled there by construction: allowed
// below rather than repeated as `cfg_attr` on every site. `[lints.clippy]` is not used
// because it also reaches every test target, where unwrapping is the idiom.
#![cfg_attr(not(test), deny(clippy::unwrap_used, clippy::expect_used))]
#![cfg_attr(test, allow(unfulfilled_lint_expectations))]
// `log_line!` in place of `eprintln!`, which panics where nobody can read stderr. See `stderr`.
#![deny(clippy::print_stderr)]

/// A gate's findings as a forge renders them: GitHub workflow commands and SARIF (#2540).
mod annotate;
mod archive;
mod asks;
mod authorship;
mod capabilities;
/// What a `cites:` entry is found to say, and the reading of a local one (#1635). Private:
/// `lint`'s citation checks and `derive` are its callers, and neither is reached from outside.
mod citation;
mod claims;
/// The parser the binary runs, where a test can ask it what the surface is (#2692).
#[doc(hidden)]
pub mod cli;
mod cmd;
// Not feature-gated. `.yidam/config.toml` carries `[lint] escalate_after`, and `lint` is
// in the light `reports` binary — gating this on `index` made the corpus's own declaration
// unreadable in the build most repositories actually install.
/// What a calculator worked out, read back (#1028). Private like [`corpus`]: nothing outside
/// the crate reads a signal table today, and the dependency runs the same way — the library
/// owns the record format and `embed`, `doctor` and `status` consume it.
mod computed;
mod config;
mod conflict;
/// What a corpus is made of (#924). Private, like [`cmd`]: nothing outside the crate reads
/// a [`corpus::Node`] today, and the point of the module is which way the dependency runs —
/// the library owns the corpus model and `lint` consumes it, rather than the reverse.
mod corpus;
/// What the artifact cites of its corpus (RFC-0028 A6, #577). Private: its types reach the
/// API through [`kuten::Report`], and the walk is `lint`'s and `kuten check`'s alone.
mod coupling;
pub mod dates;
pub mod deps;
mod derive;
pub mod embed_config;
#[cfg(feature = "vector-read")]
pub mod embedding;
pub mod env;
mod findings;
pub mod git;
/// The typed calculator arm (RFC-0042) — its vocabulary always, its engine behind a feature.
///
/// **Not gated, since #1099.** The engine — the VM, the budget, the marshalling and the typecheck
/// — is behind `calculators-gluon`, which a build can leave out, and the module declares which of
/// its items are which. What is left in every build is the *vocabulary*: the closed prelude, the
/// excluded modules and the macro refusal, which are text and need no gluon. `yidam lint` reads
/// them, so the light binary refuses a calculator script that invokes a macro exactly as the full
/// one does. The module note explains why the arm's purity needs two mechanisms rather than the
/// one the RFC argued for, and where the feature line now falls.
pub mod gluon_arm;
/// The grouped `--help`, and the one table of which group a command is in and whether it writes.
#[doc(hidden)]
pub mod help;
pub mod index_source;
/// What a corpus declares its practice is aimed at (RFC-0028). Public so the guards over
/// the shipped profiles can parse them the way the binary does, rather than a second way.
pub mod kuten;
mod markdown;
mod newer;
mod parse;
mod paths;
/// The rules a repository writes about itself (RFC-0024). Public so the equivalence
/// tests can hold it beside the Rust guards it re-expresses.
pub mod policy;
/// Ending a child together with every process it started (#2646).
mod process_tree;
/// A corpus written by a program rather than by people (RFC-0064).
mod projection;
mod prose;
/// The markdown links in prose and their `#L` fragments (#1635). Private: [`LineFragment`]
/// reaches the API through the `cmd` re-export below, and `lint` re-exports the rest to its checks.
mod prose_link;
pub mod provenance;
mod public_base;
mod publish;
mod reading;
mod record_format;
#[cfg(feature = "pdf-text")]
#[doc(hidden)]
pub use reading::{child as read_pdf_child, CHILD as READ_PDF_CHILD};
mod regen;
pub mod report;
/// Which of a node's properties belong in its embedding although they are not prose (#717).
/// Named for the question rather than for [`retrieval`], which answers a different one: that
/// module is how a search is *run*, this one is what a node is made retrievable *on*.
mod retrievable;
/// How text becomes entry nodes. Public for the reason [`vault`] is: the vocabulary a search
/// answers in — [`retrieval::Hit`] and [`retrieval::Filter`] — is shared by a local scan and a
/// remote vector index, and [`s3vectors`] has to be able to speak it.
pub mod retrieval;
/// What a contribution is scored on. Public for the reason [`kuten`] is: the guard that holds
/// the declared criteria to the implemented ones has to be able to ask both sides.
pub mod score;
/// How much a finding matters (#1635). Private: [`LINT_SEVERITIES`] reaches the API through the
/// `cmd` re-export below, and `lint`'s model re-exports both items to its checks.
mod severity;
/// A name made from text, for every command that names a file or a branch (#2703).
mod slug;
pub mod universal;
/// What a derived repository has said to the template it came from (#1469): citations of
/// the template's tracker, and the paths `directories.md` does not lay out.
pub mod upstream;
// Ungated, and that is the design rather than an oversight. The vault's addressing, cache
// and `file://` backend need only `sha2`, `hex` and std — all base dependencies — so the
// light build every derived repository installs can hash, cache, verify and read a vault
// on a mounted archive. The transport is what a feature will buy, which is the split
// `deps.rs` already arrived at for `tonpa`.
/// The S3 Vectors transport (RFC-0033). Ungated for the reason [`vault`] gives about its own
/// addressing: everything that decides what would be sent and what came back needs only
/// dependencies the light build already has, so every pull request compiles and tests it. Only
/// the I/O is behind `s3-vectors`, and only embedding a query is behind `vector-read`.
pub mod s3vectors;
/// Source packs (RFC-0048): how an identifier resolves, and the pins a corpus vendors packs
/// by. Public for the reason [`policy`] is: `tests/suite/task_layer.rs` holds the vendor task's
/// shell range check to the one [`sources::version`] implements.
pub mod sources;
/// `--staged` on the corpus gates (RFC-0070). Public because `main.rs` dispatches to it.
pub mod staged;
/// A line on stderr that neither fails its caller (#2779) nor holds up a server (#2797).
mod stderr;
mod table;
/// Which public names are experimental or deprecated (#2536). Public because `main.rs` marks its
/// help from it and the gates read it.
pub mod tiers;
/// What git tracks at a root (#1635). Private: `coupling` and the commands are its callers.
mod tracked;
pub mod vault;
mod walk;
mod warehouse;
/// Replacing a file in one step, for the files yidam rewrites whole (#3282).
mod whole_file;
/// The `yidam` commands a GitHub workflow calls (#2601). Private but for [`scan_workflows`],
/// which the binary's gate over the scaffold asks with the binary's own command tree.
mod workflow_calls;
/// What a linked worktree on a detached HEAD can do next (#2563).
mod worktree;
/// YAML read and written a line at a time (#2703). Below `cmd`, so that `findings` writes a
/// record's `detail` by the rule the commands write every other scalar by.
mod yaml_text;
#[doc(hidden)]
pub use workflow_calls::{scan as scan_workflows, Scan, Skipped, Unknown};

/// How a file a person writes is held to its parser, key by key (#2764, #2765).
#[cfg(test)]
mod file_keys;
/// The golden helper the `gates` and `suite` test binaries share, compiled into the unit tests
/// too, so a golden held here is compared and rewritten by the same rule (#1634).
#[cfg(test)]
#[path = "../tests/common/golden.rs"]
mod golden;

/// The one outbound HTTP client constructor (#2212): the TLS provider and root store every
/// connection shares. `_outbound` holds the crates it needs, and every feature that opens a
/// connection implies it (#2699).
#[cfg(feature = "_outbound")]
pub mod outbound;

/// The one tokio runtime (#930). Compiled for exactly the features that pull `tokio` —
/// `tests/gates/light_build.rs` derives that set from Cargo.toml and holds this list to it.
#[cfg(any(
    feature = "tonpa",
    feature = "vault-s3",
    feature = "s3-vectors",
    feature = "catalog-fetch",
    feature = "serve-http",
    feature = "github-app",
))]
pub mod runtime;

pub mod model;

/// What each fuzz target does with its bytes (#2544). In no build but the fuzzers' and this
/// crate's own tests.
#[cfg(any(test, fuzzing))]
#[doc(hidden)]
pub use cmd::fuzz;

#[doc(hidden)]
pub use cmd::regen_generator_command;
/// Every REGEN generator `yidam regen` runs, and the command line that prints each one's block.
/// Public so `help.rs` — which lives in the binary, a separate compilation unit — can assert
/// that none carries the write marker, and the suite can run each as a command.
#[doc(hidden)]
pub use cmd::regen_generator_names;
#[cfg(feature = "tonpa")]
#[doc(hidden)]
pub use cmd::tonpa;
#[cfg(feature = "tonpa")]
#[doc(hidden)]
pub use cmd::TonpaArgs;
/// The steps every cluster workflow runs ahead of the manifest's. Public so the suite that
/// drives a workflow's pods derives the steps it runs from the set the binary runs, rather
/// than from a list of names that stops covering a fourth built-in without going red.
#[doc(hidden)]
pub use cmd::CLUSTER_BUILTINS;
/// Top-level paths `yidam clone` copies. Public so the guard that holds the template root to
/// the bootstrap protocol reads the list the copy reads.
#[doc(hidden)]
pub use cmd::INHERITED;
/// Top-level paths `yidam clone` is known to leave behind. Public for the same reason: the
/// guard holds every top-level path to one of the two lists.
#[doc(hidden)]
pub use cmd::NOT_INHERITED;
/// The seed kinds `yidam samudaya-audit` accepts. See [`samudaya_seed_kind`].
#[doc(hidden)]
pub use cmd::SAMUDAYA_KINDS;
/// The directories that make a checkout the template. Public for the same reason as
/// [`NOT_INHERITED`]: the guard over `yidam clone` builds a fixture that has to be a
/// template, and a fixture restating the predicate would go on satisfying itself.
#[doc(hidden)]
pub use cmd::TEMPLATE_MARKERS;
#[doc(hidden)]
pub use cmd::{
    citation_label_not_cited, citation_range_stated_twice, collect_line_citations,
    dead_line_citation, label_range, label_symbols, parse_bench_goals, relocate,
    slid_line_citation, unverified_line_citation, AgentsIndexArgs, BackfillArgs, BenchArgs,
    BenchGoal, BenchGoalSet, BundleArgs, BundleStatusArgs, CatalogArgs, CatalogAuditArgs,
    CatalogExtractArgs, CatalogFetchArgs, CatalogProfileArgs, CheckDiffArgs, ClaimsArgs, CloneArgs,
    ClusterArgs, CohortArgs, CorpusIndexArgs, CountArgs, CoversArgs, CratesIndexArgs, CycleArgs,
    DecisionsLogArgs, DeriveArgs, DiffArgs, DispatchArgs, DoctorArgs, DueArgs, EmbedArgs,
    EstimateArgs, ExportArgs, ExportOptions, FitArgs, FormatArg, GatesArgs, GatherArgs, GraphArgs,
    GraphCheckArgs, HookArgs, HookEvent, ImportArgs, IndexArgs, IndexBuildArgs, IndexPushArgs,
    IndexStatusArgs, IndexVerifyArgs, InitArgs, IntersectArgs, KutenArgs, LineCitation,
    LineFragment, LintArgs, LintCheck, LintViolation, LogArgs, MigrateArgs, ModelArgs,
    NativeSkillsArgs, NeighborsArgs, OpenQuestionsArgs, OverlayArgs, PackArgs, PackagesIndexArgs,
    PhaseArgs, PhasesArgs, PolicyArgs, PracticeArgs, PreludeNorm, ProposeArgs, QueryArgs,
    RecordArgs, RegenArgs, Relocation, RenameArgs, ReplayArgs, RetrieveArgs, RootArg, RoutesArgs,
    RunArgs, SamudayaAuditArgs, SanghaArgs, SchemaArgs, ScoreArgs, ServeArgs, ShowArgs, SignalArgs,
    SkillsIndexArgs, SourceArgs, StatusArgs, VaultArgs, VaultStatusArgs, VendorArgs,
    VocabularyArgs, ACT_KINDS, COMMIT_KINDS, CYCLE_SOURCES, DEFAULT_CLASSES, LINT_SEVERITIES,
    PRELUDE_NORMS,
};
/// The reader of `.yidam/bench/questions.yml`, the set an answer is scored against (#2638).
/// `lint` holds a set to its corpus, and `question_set_checks` is those checks alone, so the
/// gate over the shipped sets runs the code a derived repository runs (#2654). Hidden: both are
/// for that gate.
#[doc(hidden)]
pub use cmd::{
    parse_bench_questions, question_set_checks, BenchQuestion, BenchQuestionSet,
    BENCH_QUESTIONS_FILE,
};
/// The generator behind `yidam bench --scaling --write`, so a journey can write a corpus and
/// check what the commands say against the graph it was written from (#2144, #2684). Hidden:
/// the generator is the benchmark's.
#[doc(hidden)]
pub use cmd::{scaling_config, ScalingCorpusSpec, SynthCorpus, SynthNode, WrittenScalingCorpus};

/// The `kind` a samudaya seed file declares, or `None` where it declares none.
///
/// Exposed for `tests/suite/samudaya_examples.rs`, which validates the domain seed sets under
/// `samudaya/examples/`. `samudaya-audit` deliberately does not read them — it skips
/// `examples/`, and that skip is the whole reason those sets are inert rather than live
/// seeds of this repository — so the test is the only thing that can hold them to the
/// vocabulary. It goes through the same parse the command uses; a second reading of the
/// frontmatter would be a second opinion about what a seed file is.
#[doc(hidden)]
pub fn samudaya_seed_kind(text: &str) -> Option<String> {
    parse::parse_samudaya_seed(text).kind
}

/// The per-class schemas compiled from a repository's own ontology.
///
/// Exposed for the test suite that holds the compiler and the gate to the same corpus. It
/// takes a root rather than resolving one so it can run against a materialized fixture.
#[doc(hidden)]
pub fn class_schemas_at(root: &std::path::Path) -> Vec<(String, String, serde_json::Value)> {
    cmd::class_schemas(root)
}

/// The repository-independent schemas, as `(filename, bytes)` exactly as `yidam schema`
/// writes them.
///
/// Exposed for the gate that holds the spec asset's committed copies to what the binary emits.
#[doc(hidden)]
pub fn core_schemas_rendered() -> anyhow::Result<Vec<(&'static str, String)>> {
    cmd::schema_all()
        .into_iter()
        .map(|(file, _, body)| Ok((file, cmd::schema_render(body)?)))
        .collect()
}

/// Every check id and its declared severity. Exposed for the surface roster, which the binary's
/// own tests write because only the binary holds the command tree (#2589).
#[doc(hidden)]
pub use cmd::declared_checks;
#[doc(hidden)]
pub use paths::{note_absent_corpus, running_binary_note, warn_if_shadowed};
pub use report::Format;
/// How `main` says why a command failed, before it exits.
#[doc(hidden)]
pub use stderr::{say_last, HeardOnPanic};
