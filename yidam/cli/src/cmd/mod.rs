mod args;
mod backfill;
mod bench;
mod build;
mod bundle;
pub(crate) mod catalog;
pub(crate) mod check_diff;
mod clone;
pub(crate) mod cohort;
pub(crate) mod corpus;
// `pub(crate)` so `regen.rs` can name `count::NAME` and `count::COMMAND_PREFIX`. The two
// generators whose command carries an argument are this one and `signal`, and both facts about
// that shape — the name `PARAMETERISED` holds and the prefix `unclaimed_in` matches — are
// spelled there once.
pub(crate) mod count;
mod covers;
pub(crate) mod cycle;
pub(crate) mod decisions;
mod derive;
mod diff;
mod doctor;
pub(crate) mod due;
mod embed;
pub(crate) mod estimate;
mod export;
mod export_graphml;
mod export_llms;
#[cfg(feature = "export-graph")]
mod export_rdf;
#[cfg(feature = "export-sqlite")]
mod export_sqlite;
mod export_web;
mod export_web_data;
pub(crate) mod fit;
#[cfg(any(test, fuzzing))]
pub mod fuzz;
mod gates;
mod gates_run;
pub(crate) mod graph;
pub(crate) mod hook;
// `vector-read`, the same build that reads an index: building one writes `corpus.arrow` from
// a batch already in memory, and needs the model and the encoder and nothing else (#1287).
pub(crate) mod import;
mod index;
#[cfg(feature = "vector-read")]
pub(crate) mod index_build;
// Ungated: every build parses `index build`, and the one without the build refuses it.
mod index_build_args;
mod index_verify;
mod init;
mod init_example;
// `vector-read`: pushing an index decodes one. `s3-vectors` is the transport, and it is in the
// default set.
pub(crate) mod cluster;
pub(crate) mod dispatch;
pub(crate) mod gather;
#[cfg(all(feature = "vector-read", feature = "s3-vectors"))]
mod index_push;
// Ungated: every build parses `index push`, and the one without the push refuses it.
mod index_push_args;
pub(crate) mod intersect;
pub(crate) mod kuten;
pub(crate) mod lint;
mod log;
mod lsp;
mod migrate;
mod migrate_blocks;
pub(crate) mod migrate_findings;
pub(crate) mod migrate_lifts;
pub(crate) mod migrate_locations;
pub(crate) mod migrate_move;
mod migrate_op;
pub(crate) mod migrate_pins;
pub(crate) mod migrate_promote;
pub(crate) mod migrate_reclass;
pub(crate) mod migrate_references;
pub(crate) mod migrate_remove;
pub(crate) mod migrate_restructure;
pub(crate) mod migrate_routes;
pub(crate) mod migrate_scaffold;
mod migrate_tool_hooks;
pub(crate) mod migrate_used_by;
pub(crate) mod migrate_write;
pub(crate) mod model;
pub(crate) mod native_skills;
pub(crate) mod operational;
mod overlay;
pub(crate) mod pack;
// What of the template `clone` copies and what it withholds (#2710). It uses nothing from
// the crate, so that a second reader can include the file itself.
pub(crate) mod payload;
pub(crate) mod phase;
pub(crate) mod phases;
pub(crate) mod policy;
pub(crate) mod practice;
pub(crate) mod propose;
pub(crate) mod query;
mod record;
mod regen;
pub(crate) mod registry;
mod rename;
mod rename_filters;
pub(crate) mod rename_questions;
mod replay;
mod retrieve;
pub(crate) mod review;
mod routes;
pub(crate) mod run;
mod samudaya_audit;
mod sangha;
mod schema;
pub(crate) mod score;
pub(crate) mod serve;
mod show;
pub(crate) mod signal;
pub(crate) mod source;
pub(crate) mod status;
pub(crate) mod template_source;
mod to_stage;
#[cfg(feature = "tonpa")]
pub mod tonpa;
// The tracked set, shared by the two commands that copy this repository into another one:
// `clone` and `overlay` (#912, #984).
pub(crate) mod tracked;
// Ungated. The store, the cache and the `file://` backend need no network, and the light
// build every derived repository installs is the one that most needs to read a vault it
// cannot push to.
mod vault;
mod vendor;
mod vocabulary;
mod web;

pub use args::{FormatArg, GateFormatArg, RootArg};
pub use backfill::BackfillArgs;
pub use bench::args::BenchArgs;
pub use bench::on_disk::{CorpusSpec as ScalingCorpusSpec, WrittenCorpus as WrittenScalingCorpus};
pub use bench::questions::{
    parse_questions as parse_bench_questions, Question as BenchQuestion,
    QuestionSet as BenchQuestionSet, QUESTIONS_FILE as BENCH_QUESTIONS_FILE,
};
pub use bench::scaling::{config as scaling_config, SynthCorpus, SynthNode};
pub use bench::{parse_goals as parse_bench_goals, Goal as BenchGoal, GoalSet as BenchGoalSet};
pub use build::{crates_index, packages_index, CratesIndexArgs, PackagesIndexArgs};
pub use bundle::BundleArgs;
pub use catalog::args::CatalogFetchArgs;
pub use catalog::{CatalogArgs, CatalogAuditArgs, CatalogExtractArgs, CatalogProfileArgs};
pub use check_diff::CheckDiffArgs;
pub use clone::{CloneArgs, INHERITED, NOT_INHERITED, TEMPLATE_MARKERS};
pub use cohort::{CohortArgs, Norm as PreludeNorm, NORMS as PRELUDE_NORMS};
pub use corpus::args::GraphCheckArgs;
pub use corpus::{CorpusIndexArgs, OpenQuestionsArgs};
pub use count::CountArgs;
pub use covers::CoversArgs;
pub use cycle::{CycleArgs, CYCLE_SOURCES};
pub use decisions::{decisions_log, DecisionsLogArgs};
pub use derive::DeriveArgs;
pub use diff::DiffArgs;
pub use doctor::DoctorArgs;
pub use due::{DueArgs, ACT_KINDS};
pub use embed::EmbedArgs;
pub use estimate::EstimateArgs;
pub use export::{ExportArgs, ExportOptions};
pub use fit::FitArgs;
pub use gates::{gates, GatesArgs};
pub use graph::{GraphArgs, NeighborsArgs};
pub use hook::{HookArgs, HookEvent};
pub use index::IndexArgs;
pub use index_build_args::IndexBuildArgs;
pub use index_push_args::IndexPushArgs;
pub use index_verify::IndexVerifyArgs;
pub use init::{InitArgs, DEFAULT_CLASSES};
pub use intersect::IntersectArgs;
pub use kuten::KutenArgs;
pub use lint::args::LintArgs;
pub use lint::questions::at_root as question_set_checks;
pub use lint::{
    citation_label_not_cited, citation_range_stated_twice, collect_line_citations,
    dead_line_citation, label_range, label_symbols, relocate, slid_line_citation,
    unverified_line_citation, Check as LintCheck, LineCitation, LineFragment, Relocation,
    Violation as LintViolation, LINT_SEVERITIES,
};
pub use lsp::serve_lsp;
pub use routes::{routes, RoutesArgs};

pub use cluster::builtin::BUILTINS as CLUSTER_BUILTINS;
pub use cluster::ClusterArgs;
pub use dispatch::DispatchArgs;
pub use gather::GatherArgs;
pub use log::LogArgs;
pub use overlay::OverlayArgs;
pub use pack::PackArgs;
pub use phase::PhaseArgs;
pub use phases::PhasesArgs;
pub use practice::PracticeArgs;
pub use propose::ProposeArgs;
pub use query::{query, QueryArgs};
pub use regen::RegenArgs;
// For `help.rs`'s guard that every generator carries the write marker — see
// `regen::generator_names`.
pub use regen::generator_command as regen_generator_command;
pub use regen::generator_names as regen_generator_names;
// `doctor` asks the same question `regen --check` asks, through the same generator list.
pub use import::ImportArgs;
pub use migrate::MigrateArgs;
pub use model::ModelArgs;
pub use native_skills::{native_skills, NativeSkillsArgs};
pub use policy::PolicyArgs;
pub use record::RecordArgs;
pub(crate) use regen::{
    carries_a_block, fold_for, stale_blocks, stale_blocks_from, unclaimed_blocks,
    unclaimed_blocks_at, Refreshed, RegenFailed,
};
pub use registry::{agents_index, skills_index, AgentsIndexArgs, SkillsIndexArgs};
pub use rename::RenameArgs;
pub use replay::ReplayArgs;
pub use retrieve::RetrieveArgs;
pub use run::RunArgs;
pub use samudaya_audit::{SamudayaAuditArgs, VALID_KINDS as SAMUDAYA_KINDS};
pub use sangha::SanghaArgs;
pub use schema::{all as schema_all, class_schemas, render as schema_render, SchemaArgs};
pub use score::ScoreArgs;
pub use serve::ServeArgs;
pub use show::{ClaimsArgs, ShowArgs};
pub use signal::SignalArgs;
pub use source::SourceArgs;
pub use status::{index_status, IndexStatusArgs, StatusArgs};
pub(crate) use status::{index_status_data, index_status_from};
#[cfg(feature = "tonpa")]
pub use tonpa::TonpaArgs;
pub use vault::{vault_status, VaultArgs, VaultStatusArgs};
pub use vendor::VendorArgs;
pub use vocabulary::{VocabularyArgs, COMMIT_KINDS};
pub use web::{bundle_status, BundleStatusArgs};

/// Every check id a report can carry, as `<command>:<id>`, with the severity it is declared at.
///
/// `lint`, `derive check` and `check-diff` declare a severity per check, and `check-diff` lowers
/// its one to `info` in a declared region. `doctor` answers a verdict per run and declares none.
/// `cycle` and `propose` carry `lint`'s ids too; what is listed under them is what they add.
pub fn declared_checks() -> Vec<(String, Option<&'static str>)> {
    let lint = lint::declared().map(|(id, s)| ("lint", id.to_string(), Some(s)));
    let derive = crate::derive::CHECKS
        .iter()
        .map(|(id, s)| ("derive", id.to_string(), Some(*s)));
    let diff = std::iter::once((
        "check-diff",
        check_diff::CHECK.to_string(),
        Some(crate::severity::Severity::Warn),
    ));
    let doctor = doctor::declared().map(|id| ("doctor", id.to_string(), None));
    let cycle = cycle::OWN_CHECKS
        .iter()
        .map(|id| ("cycle", id.to_string(), None));
    let propose = propose::own_checks()
        .into_iter()
        .map(|id| ("propose", id, None));
    lint.chain(derive)
        .chain(diff)
        .chain(doctor)
        .chain(cycle)
        .chain(propose)
        .map(|(command, id, s)| (format!("{command}:{id}"), s.map(|s| s.as_str())))
        .collect()
}

// `has_open_claim` lived here and was a `text.contains("[open]")`. It is
// `claims::has_open_claim` now — one predicate, reading structure as well as prose. See
// `claims.rs` for what a text-only scan cost a consumer: 2 open questions found out of 26.

#[cfg(test)]
mod file_keys;
