//! The parser #991 moves to, as a second backend that only tests build.
//!
//! [`super::backend`] is the shipped one and reads through `serde_yaml_ng`. This reads the
//! same text through `serde-saphyr` into the same [`Value`], so that `parser_comparison` can
//! hold the two against each other over every tracked document. It is the only file besides
//! `backend.rs` and `tests.rs` that names a YAML library, and `yaml_facade` lists it.
//!
//! [`options`] is the whole of what was tuned, in one place. Change 4 of #991 reuses it when
//! the shipped backend switches; until then nothing outside `cfg(test)` can reach it.

use super::Value;
use serde::Deserialize;
use serde_saphyr as lib;

/// The error `serde-saphyr` reports.
pub(super) type Error = lib::Error;

/// The option set recorded on #991, 2026-12-04, and measured over 17,935 tracked documents in
/// 20 repositories: under it no document read to a different tree than under `serde_yaml_ng`,
/// and none that the old parser reads was refused. Each line answers a difference that the
/// defaults had:
///
/// - `leading_zero_numbers_as_strings`: `00060` is text, as `serde_yaml_ng` reads it, not 60;
/// - `underscored_numbers_as_strings`: `1_000` likewise;
/// - `strict_booleans`: only `true` and `false` are booleans, so `yes`, `no`, `on`, `off`,
///   `y` and `n` stay text. The defaults read them as booleans in 63 documents, among them
///   `symbol: y` and `unit: N` in 4 corpus nodes, and the `on:` key of every workflow file;
/// - `emit_comments: false`: 19 workflow files are refused with "too many buffered comments
///   while looking ahead" otherwise;
/// - `duplicate_keys: Error`: a repeated key is refused, as before;
/// - `merge_keys: AsOrdinary`: `<<` is a key, as `serde_yaml_ng` reads it (the facade's tests
///   hold what that is);
/// - `non_finite_float_policy: PassThrough`: `.inf` and `.nan` are read, so a file holding one
///   can be reported, as `corpus/value.rs` and lint do;
/// - `with_snippet: false`: an error is one line, as the old parser's was, because tests and
///   callers print it.
pub(super) fn options() -> lib::Options {
    // `Options` is `#[non_exhaustive]`, so it is built from its default and not as a literal.
    let mut options = lib::Options::default();
    options.leading_zero_numbers_as_strings = true;
    options.underscored_numbers_as_strings = true;
    options.strict_booleans = true;
    options.emit_comments = false;
    options.duplicate_keys = lib::DuplicateKeyPolicy::Error;
    options.merge_keys = lib::MergeKeyPolicy::AsOrdinary;
    options.non_finite_float_policy = lib::NonFiniteFloatPolicy::PassThrough;
    options.with_snippet = false;
    options
}

/// One document, read as the shipped backend's `from_str` reads one.
pub(super) fn from_str<'de, T>(text: &'de str) -> Result<T, Error>
where
    T: Deserialize<'de>,
{
    lib::from_str_with_options(text, options())
}

/// One document as a [`Value`].
pub(super) fn read(text: &str) -> Result<Value, Error> {
    from_str(text)
}
