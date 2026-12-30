//! Yidam's corpus types and parity surface: the Rust reference implementation.
//!
//! The modules documented here are the parity surface. Each has a TypeScript and a Python
//! counterpart, and `yidam/sdks/parity` holds the three to one answer. This crate's version
//! number is a promise about these modules: a breaking change to one takes a minor while the
//! crate is at 0.x, and `cargo semver-checks` refuses a release that breaks one without it.
//!
//! # Two modules are outside that promise
//!
//! `yidam_core::yaml` and `yidam_core::frontmatter` are the `yidam` CLI's own library. They are
//! in this crate because the CLI's publish to crates.io needs them there, and for no other
//! reason. They are `#[doc(hidden)]`: these pages do not list them, the semver check does not
//! read them, and **any release, a patch included, may change or remove anything in them**.
//! No other SDK has either module. Since 0.27.0.
//!
//! Some public fields of the documented modules hold a type from `yaml`
//! (`corpus::CorpusInstance::extra` is a `yaml::Mapping`). That a field exists, and which type
//! it names, is covered. What that type's own methods are is not. Read such a field through
//! `to_json()` or `serde`, or pin this crate to an exact version.

pub mod alias;
pub mod corpus;
pub mod embed;
pub mod findings;
// Outside the crate's compatibility promise; see the crate docs above. The set of hidden
// modules is held to exactly these two by `core_semver_scope` in the CLI's gates.
#[doc(hidden)]
pub mod frontmatter;
pub mod git;
pub mod markdown;
pub mod markers;
pub mod ontology;
pub mod prose;
pub mod step;
pub mod uri;
#[doc(hidden)]
pub mod yaml;
