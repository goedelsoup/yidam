//! The YAML parser and emitter under [`super`], and the only file that names them.
//!
//! Everything else in this crate and in the CLI reads and writes YAML through the functions
//! of `yaml`, which call these. The library is `serde-saphyr` (#991), safe Rust over the
//! `granit-parser` scanner, which replaced `serde_yaml_ng` and the transpiled C under it. It has
//! no tree type, so [`super::convert`] holds the conversions to and from [`Value`].

use super::convert::{self, ConvertError};
use super::Value;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_saphyr as lib;
use std::fmt::{self, Debug, Display};

/// The backend's error: the parser's, the writer's, or a conversion's. `yaml::Error` wraps one
/// and shows its text unchanged.
pub(super) enum Error {
    Read(lib::Error),
    Write(lib::SerializeError),
    Convert(ConvertError),
}

impl From<ConvertError> for Error {
    fn from(error: ConvertError) -> Self {
        Self::Convert(error)
    }
}

impl Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(e) => Display::fmt(e, formatter),
            Self::Write(e) => Display::fmt(e, formatter),
            Self::Convert(e) => Display::fmt(e, formatter),
        }
    }
}

impl Debug for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(e) => Debug::fmt(e, formatter),
            Self::Write(e) => Debug::fmt(e, formatter),
            Self::Convert(e) => Debug::fmt(e, formatter),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Read(e) => e.source(),
            Self::Write(e) => e.source(),
            Self::Convert(_) => None,
        }
    }
}

/// Byte offset, line and column of an error, where the parser knows them.
pub(super) fn location(error: &Error) -> Option<(usize, usize, usize)> {
    let Error::Read(error) = error else {
        return None;
    };
    let at = error.location()?;
    let span = at.span();
    let index = span.byte_offset().unwrap_or_else(|| span.offset());
    Some((
        usize::try_from(index).ok()?,
        usize::try_from(at.line()).ok()?,
        usize::try_from(at.column()).ok()?,
    ))
}

/// How every document is read. Measured on #991 over 17,935 tracked documents in 20
/// repositories (2026-12-04): under these options no document read to a different tree than
/// under `serde_yaml_ng`, and none that it read was refused. Each line answers a difference that
/// the defaults had:
///
/// - `leading_zero_numbers_as_strings`: `00060` is text, not 60;
/// - `underscored_numbers_as_strings`: `1_000` likewise;
/// - `strict_booleans`: only `true` and `false` are booleans, so `yes`, `no`, `on`, `off`, `y`
///   and `n` stay text. The defaults read them as booleans in 63 documents, among them
///   `symbol: y` and `unit: N` in 4 corpus nodes, and the `on:` key of every workflow file;
/// - `emit_comments: false`: 19 workflow files are refused with "too many buffered comments
///   while looking ahead" otherwise;
/// - `duplicate_keys: Error`: a repeated key is refused;
/// - `merge_keys: AsOrdinary`: `<<` is a key like any other;
/// - `non_finite_float_policy: PassThrough`: `.inf` and `.nan` are read, so a file holding one
///   can be reported, as `corpus/value.rs` and lint do;
/// - `with_snippet: false`: an error is one line, because tests and callers print it.
///
/// And two that the switch decided, for typed reads that no tracked file exercises:
///
/// - `null_as_string`: `name:` with nothing after it, into a `String`, is the empty string, and
///   `name: ~` is `~`, as before;
/// - `ignore_binary_tag_for_string`: `!!binary aGVsbG8=` into a `String` is the text written,
///   not the bytes it encodes.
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
    options.null_as_string = true;
    options.ignore_binary_tag_for_string = true;
    options
}

/// How every document is written.
///
/// The writer's defaults, but for one: a long line stays one line. With the default, a string
/// past 80 characters is written as a folded block (`>`), wrapped at spaces, which reads back as
/// the same string and is not how a person writes a description. A string with a newline in it
/// is a literal block (`|`), as it always was.
fn write_options() -> lib::SerializerOptions {
    let mut options = lib::SerializerOptions::default();
    options.folded_wrap_chars = usize::MAX;
    options
}

/// One document, into `T`.
///
/// Through the parser directly, which keeps the error's position. Where the parser refuses a
/// null that YAML files here have always used for "empty" (`links:` with nothing after it, a
/// document that is only `---`), the document is read as a tree and converted, and
/// [`convert`] reads those nulls as empty. If that fails too, the parser's own error is the
/// one reported.
pub(super) fn from_str<'de, T>(text: &'de str) -> Result<T, Error>
where
    T: Deserialize<'de>,
{
    match lib::from_str_with_options(text, options()) {
        Ok(value) => Ok(value),
        Err(direct) => match lib::from_str_with_options::<Value>(text, options()) {
            Ok(tree) => convert::from_value(tree).map_err(|_| Error::Read(direct)),
            Err(_) => Err(Error::Read(direct)),
        },
    }
}

pub(super) fn from_slice<'de, T>(bytes: &'de [u8]) -> Result<T, Error>
where
    T: Deserialize<'de>,
{
    match std::str::from_utf8(bytes) {
        Ok(text) => from_str(text),
        Err(_) => lib::from_slice_with_options(bytes, options()).map_err(Error::Read),
    }
}

pub(super) fn to_string<T>(value: &T) -> Result<String, Error>
where
    T: ?Sized + Serialize,
{
    /// The writer takes a sized value, and `to_string` is asked for `str` and slices too.
    struct Sized<'a, T: ?core::marker::Sized>(&'a T);
    impl<T: ?core::marker::Sized + Serialize> Serialize for Sized<'_, T> {
        fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
            self.0.serialize(serializer)
        }
    }
    lib::to_string_with_options(&Sized(value), write_options()).map_err(Error::Write)
}

/// Each document of a stream, read up to and including the first that fails.
///
/// Read eagerly: the parser's streaming reader borrows its input for as long as it runs, and
/// these streams are files already in memory. A document that is only null (an empty one
/// between two `---`) is not one the parser yields, and empty text is one null document.
pub(super) fn documents(text: &str) -> impl Iterator<Item = Result<Value, Error>> + '_ {
    let mut reader = text.as_bytes();
    let mut out = Vec::new();
    for document in lib::read_with_options::<_, Value>(&mut reader, options()) {
        let failed = document.is_err();
        out.push(document.map_err(Error::Read));
        if failed {
            break;
        }
    }
    if out.is_empty() {
        out.push(Ok(Value::Null));
    }
    out.into_iter()
}

pub(super) fn to_value<T>(value: T) -> Result<Value, Error>
where
    T: Serialize,
{
    Ok(convert::to_value(&value)?)
}

pub(super) fn from_value<T>(value: Value) -> Result<T, Error>
where
    T: DeserializeOwned,
{
    Ok(convert::from_value(value)?)
}
