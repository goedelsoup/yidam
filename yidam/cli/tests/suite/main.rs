//! The tests that start the `yidam` binary, linked as one test binary (#1488).
//!
//! Every module here was once a file of its own under `tests/`, and so a crate of its own:
//! a separate link of the whole library, after every edit to it, three feature sets per
//! `ci-cli-full`. [`gates`](../gates/main.rs) did this for the files that only read the
//! repository (#1010) and left these behind because they spawn the binary. That turned out
//! not to be a reason: nextest runs every test in a process of its own whichever binary holds
//! it, and none of these sets an environment variable, changes directory or keeps state in a
//! `static` that another module reads.
//!
//! Measured on macOS, one edit to a core source file then `cargo test --no-run`: 18–21s wall
//! and 114–133s of CPU across 83 units before, 7.8s and 22s across 7 after.
//!
//! Under plain `cargo test` these do share a process, as threads. A test that needs process
//! state of its own belongs in `tests/gates/test_binaries.rs`'s `OWN_BINARY`, with the
//! reason, rather than back at the top of `tests/`.
//!
//! One module per former file, each keeping its `//!` doc, which is where its argument lives.
//! A new test that starts the binary belongs here as a new `mod`. To run one module's tests:
//! `cargo test --test suite <module>::`, or `cargo nextest run -E 'binary(suite)'`.

#[path = "../common/mod.rs"]
mod common;

mod absent_corpus_note;
mod absolute_root_dotdot;
mod acyclic_ends;
mod antigravity_plugin;
// Runs a POSIX shell script for a Debian runner.
#[cfg(unix)]
mod apt_install;
mod asks;
mod backslash_link_target;
mod bench;
mod bench_baseline;
// Its stand-in for a failing build is a POSIX shell script.
#[cfg(unix)]
mod bench_commands;
mod binary_pin;
mod binary_spawns;
mod build_features;
mod capability_run;
mod catalog_diff_args;
mod catalog_extract;
mod catalog_extract_members;
mod catalog_fetch;
mod catalog_history;
mod citation_links;
mod class_derivation;
mod class_of_a_nested_node;
mod claude_plugin;
mod cli_reference;
mod closed_stderr;
// Runs the cluster scripts, which are POSIX shell for a Linux pod.
#[cfg(unix)]
mod cluster_run;
mod codex_plugin;
mod cohort;
mod command_roster;
mod commit_registers;
mod computed_signals;
mod conformance_cases;
mod count;
mod coverage_matrix;
mod covers_cli;
#[cfg(unix)]
mod crate_pin;
mod crates_index;
mod cycle_acts;
mod cycle_ledger;
mod cycle_rounds;
mod dafny_links;
mod dataset_tables;
mod decision_record_checks;
mod dependency_citations;
mod dependency_corpora;
mod derive_check;
mod derived_ci_binary;
mod derived_repo_smoke;
mod design_lint;
// Runs a POSIX shell script a maintainer runs.
#[cfg(unix)]
mod design_update;
mod detached_worktree;
mod diff_subdirectory;
mod dispatch;
mod doctor;
mod domain_articles;
mod due;
mod edges_that_point_nowhere;
mod editor_configs;
mod elector_commitments;
mod embed_dry_run;
mod embed_records;
mod example_corpus;
mod exit_codes;
mod file_not_read;
mod findings_corpus;
mod first_corpus;
mod fit;
// Its stand-in for a second build is a POSIX shell script.
#[cfg(unix)]
mod fleet_check;
mod gather;
mod git_hygiene;
mod git_spawns;
mod git_unread;
mod graph_and_count_readers_args;
mod graph_declarations;
mod graph_dotted_root;
mod history_subdirectory;
mod homebrew_formula;
// The push decodes the index it sends, and the fixture writes one with arrow.
mod ignored_files;
#[cfg(all(feature = "vector-read", feature = "s3-vectors"))]
mod index_push;
mod index_verify;
mod init_corpus;
mod install_channels;
// Runs `install.sh`, which does not install on Windows.
#[cfg(unix)]
mod install_glibc;
mod intersect;
mod intersect_collate;
mod intersect_diff;
mod journeys;
mod kept_corpus;
mod kuten_cluster;
mod library_surface;
mod link_qualifiers;
mod lint_annotations;
mod lint_baseline_pairing;
mod lint_fix;
mod lint_fix_moves;
// Runs a workflow step written in POSIX shell.
#[cfg(unix)]
mod lint_install_retry;
mod lint_lost_clock;
mod lint_resolve;
mod lint_warn_baseline;
mod mcp_act_tier;
mod mcp_profile;
mod mcp_serve;
mod mcpb_bundle;
mod migrate;
mod migrate_move;
mod migrate_reclass;
mod migrate_references;
mod migrate_remove;
mod migrate_report;
mod migrate_restructure;
mod move_staging;
mod native_skills;
mod near_copies;
mod newer_corpus;
mod node_id_spellings;
mod notes_import;
mod object_coupling;
mod one_definitions;
mod ontology_dialogue;
mod orchestration_args;
mod phase_record;
mod plain_commands_args;
mod policy;
mod private_paths;
mod projection;
mod propose;
mod query_goldens;
mod query_history;
mod quotation_undecided;
// Runs the re-vendor task, a POSIX shell script, over a stub `yidam`.
#[cfg(unix)]
mod re_vendor_pin;
mod reading_surface;
mod receipt_compat;
mod record_compat;
mod recovery_journeys;
mod regen_check;
mod regen_resolve;
mod relative_root_links;
mod release_script;
mod released_extension;
mod rename_baseline;
mod rename_references;
mod repo_detection;
mod report_commands_read;
mod report_goldens;
mod retrieval_args;
mod retrieve_cli;
mod rfc_status;
mod root_flag;
mod run_outputs;
mod run_route_claims;
mod run_stamps;
mod s3vectors_live;
mod samudaya_examples;
mod scale_journey;
mod schema_ownership;
mod score_range;
mod serve_announce;
mod serve_http;
mod serve_lsp;
mod serve_unread_stderr;
mod session_journeys;
mod show_cli;
mod signal;
mod source_add;
mod source_check;
mod source_import;
mod spec_bundle;
mod staged_gates;
mod status_readers_args;
mod subcommand_holders_args;
mod task_layer;
mod template_root;
mod template_source_packs;
mod tonpa_split;
mod tool_hooks;
mod unanswerable;
// Runs a vendored task, which is POSIX shell: mise hands it to `cmd` on Windows (#1673).
#[cfg(unix)]
mod upgrade_journey;
mod upgrade_offers;
mod upkeep_args;
mod usage_questions;
mod vault;
mod vault_materialize_root;
mod vault_s3;
mod vault_web_identity;
mod vendor_lists;
mod vendor_status;
mod vocabulary_check;
mod walkthrough_transcripts;
mod warehouse_duckdb;
mod warehouse_export;
mod watch_workflow;
mod web_export_page;
