//! The gates that read this repository, linked as one test binary (#1010).
//!
//! Every module here was once a file of its own under `tests/`, and so a crate of its own:
//! a separate link of everything it reaches, three feature sets per main run. None of them
//! needed what that bought. A gate that reads a file cannot be disturbed by another gate
//! reading a file, so the process isolation nextest gives each binary was isolating nothing.
//!
//! Measured locally (macOS, not the CI runner) on the `--all-features` tree at `-j 2`: the
//! 53 files that start no `yidam` process took 16.5s to build as separate binaries and 4.2s
//! as one, out of 31s for every test binary in the crate. Run together in one process they
//! passed unchanged; what the move needed was the path strings that named `tests/<gate>.rs`.
//!
//! What is here is the 47 of those 53 that are gates. The six left behind start the binary
//! through `common::Example::run`, or talk to a live service, and belong with the suites
//! that do.
//!
//! One module per former file, and each keeps its own `//!` doc, because that doc is where the
//! argument for its gate lives. Merging the bodies would have traded that for CI minutes.
//! A new gate that only reads files belongs here as a new `mod`, not as a new binary.

#[path = "../common/mod.rs"]
mod common;

mod agent_addresses;
mod answer_questions;
mod bootstrap_kuten;
mod bootstrap_skill;
mod build_profile;
mod build_script;
mod capability_discovery;
mod ci_reporting;
mod class_schemas;
mod cluster_image;
mod command_layer_imports;
mod config_reads;
mod contract_names;
mod core_semver_scope;
mod coverage_reporting;
mod degraded_reason_freeze;
mod deny_policy;
mod dependency_holds;
mod design_lock;
mod design_system;
mod design_tokens;
mod docs_site;
mod domain_parity_testkit;
mod edit_publish;
mod embed_parity;
mod entry_files;
mod env_names;
mod env_reads;
mod env_reference;
mod feature_split;
mod feature_tests;
mod file_formats;
mod formal_specs;
mod gluon_arm;
mod golden_helper;
mod hook_claims;
mod index_workflow;
mod install_script;
mod installed_layout_links;
mod job_timeouts;
mod kuten_prohibitions;
mod last_release;
mod light_build;
mod line_citations;
mod lint_levels;
mod lint_registry;
mod local_ci;
mod main_links;
mod mcp_contract_bump;
mod mcp_contract_digest;
mod mutation_residue;
mod outbound_client;
mod owned_protocols;
mod packaging;
mod parity_implementations;
mod path_separators;
mod plugin_mod;
mod plugin_release_ref;
mod plugin_version;
mod policy_equivalence;
mod prelude_commit_vocabulary;
mod prelude_glossary;
mod prelude_rules_and_evidence;
mod primitive_colours;
mod publish_guard;
mod quality_surface;
mod readme;
mod recorded_output;
mod repo_walks;
mod root_decisions;
mod scaffolded_config;
mod server_json;
mod spec_asset;
mod surface_roster;
mod surface_tiers;
mod symbol_pins;
mod template_pin;
mod test_binaries;
mod threat_model;
mod token_permissions;
mod toolchain_pins;
mod versioning_layers;
mod web_export_graph;
mod withheld_pointers;
mod yaml_facade;
