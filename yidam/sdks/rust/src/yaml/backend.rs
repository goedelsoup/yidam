//! The YAML parser and emitter under [`super`], and the only file that names them.
//!
//! Everything else in this crate and in the CLI reads and writes YAML through the functions
//! of `yaml`, which call these. The library is `serde-saphyr` (#991), safe Rust over the
//! `granit-parser` scanner, which replaced `serde_yaml_ng` and the transpiled C under it. It has
//! no tree type, so [`super::convert`] holds the conversions to and from [`Value`].

use super::convert::{self, ConvertError};
use super::lenient::Lenient;
use super::Value;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_saphyr as lib;
use std::fmt::{self, Debug, Display};

/// The backend's error: the parser's, the writer's, or a conversion's. `yaml::Error` wraps one
/// and shows its text unchanged.
pub(super) enum Error {
    /// The parser's, with the byte offset of its position where that is known. The parser
    /// gives a character offset where it has no byte offset, which is not one.
    /// Boxed, because the parser's error is large and every read returns this.
    Read(Box<lib::Error>, Option<usize>),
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
            Self::Read(e, _) => Display::fmt(e, formatter),
            Self::Write(e) => Display::fmt(e, formatter),
            Self::Convert(e) => Display::fmt(e, formatter),
        }
    }
}

impl Debug for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read(e, _) => Debug::fmt(e, formatter),
            Self::Write(e) => Debug::fmt(e, formatter),
            Self::Convert(e) => Debug::fmt(e, formatter),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Read(e, _) => e.source(),
            Self::Write(e) => e.source(),
            Self::Convert(_) => None,
        }
    }
}

impl Error {
    /// A parser error over `text`, with its byte offset.
    ///
    /// The parser knows the byte offset when it reads from a `str`, and not when it reads from
    /// a reader, as [`documents`] does. There it is counted from the line and the column, which
    /// count characters, over the text the parser read.
    fn read(error: lib::Error, text: &str) -> Self {
        let index = error.location().and_then(|at| {
            let span = at.span();
            match span.byte_offset() {
                Some(index) => usize::try_from(index).ok(),
                None => byte_offset(
                    text,
                    usize::try_from(at.line()).ok()?,
                    usize::try_from(at.column()).ok()?,
                ),
            }
        });
        Self::Read(Box::new(error), index)
    }
}

/// The byte offset of a one-based line and a one-based column counted in characters, or
/// `None` where `text` has no such place.
fn byte_offset(text: &str, line: usize, column: usize) -> Option<usize> {
    let start: usize = text
        .split_inclusive('\n')
        .take(line.checked_sub(1)?)
        .map(str::len)
        .sum();
    let rest = text.get(start..)?;
    let within = match rest.char_indices().nth(column.checked_sub(1)?) {
        Some((at, _)) => at,
        // One past the last character, where an error at the end of the text points.
        None if rest.chars().count() == column - 1 => rest.len(),
        None => return None,
    };
    Some(start + within)
}

/// Byte offset, line and column of an error, where the parser knows all three.
pub(super) fn location(error: &Error) -> Option<(usize, usize, usize)> {
    let Error::Read(error, index) = error else {
        return None;
    };
    let at = error.location()?;
    Some((
        (*index)?,
        usize::try_from(at.line()).ok()?,
        usize::try_from(at.column()).ok()?,
    ))
}

/// How every document is read. Measured on #991 over 17,935 tracked documents in 20
/// repositories (2026-12-04): under these options no document read to a different tree than
/// under `serde_yaml_ng`, and none that it read was refused. Measured again for 3.1.0 against
/// 2.2.0 over 23,653 documents in 23 repositories (2026-12-23): the same trees, and the same
/// bytes written back. And for 3.2.0 against 3.1.0 over 27,575 documents in 31 repositories
/// (2026-12-31): the same trees, errors and positions, and the same bytes written back. Each
/// line answers a difference that the defaults had:
///
/// - `leading_zero_numbers_as_strings`: `00060` is text, not 60;
/// - `allow_numeric_underscores: false`: `1_000` likewise (2.2.0 called it
///   `underscored_numbers_as_strings`);
/// - `lowercase_radix_prefixes_only`: `0XFF` likewise, which 3.0.0 began to read as 255;
/// - `reject_tagged_field_names: false`: a tag on a struct's field name is dropped, as one on a
///   value is. 3.0.0 began to refuse it;
/// - `strict_booleans`: only `true` and `false` are booleans, so `yes`, `no`, `on`, `off`, `y`
///   and `n` stay text. The defaults read them as booleans in 63 documents, among them
///   `symbol: y` and `unit: N` in 4 corpus nodes, and the `on:` key of every workflow file;
/// - `emit_comments: false`: 19 workflow files are refused with "too many buffered comments
///   while looking ahead" otherwise;
/// - `duplicate_keys: Error`: a repeated key is refused;
/// - `merge_keys: AsOrdinary`: `<<` is a key like any other;
/// - `non_finite_float_policy: PassThrough`: `.inf` and `.nan` are read, so a file holding one
///   can be reported, as `corpus/value.rs` and lint do;
/// - `with_snippet: false`: an error is one line, because tests and callers print it;
/// - `budget`: the caps on size that `serde_yaml_ng` did not have are lifted. A computed table
///   over a large corpus is past the default 250,000 nodes. The caps on aliases and anchors
///   stay, which keep a document of nested aliases from expanding without end, and so does
///   the cap of 64 levels of nesting: `serde_yaml_ng` allowed 128, and this parser overflows
///   a test thread's stack well before that, which aborts the process instead of refusing.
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
    options.allow_numeric_underscores = false;
    options.lowercase_radix_prefixes_only = true;
    options.reject_tagged_field_names = false;
    options.strict_booleans = true;
    options.emit_comments = false;
    options.duplicate_keys = lib::DuplicateKeyPolicy::Error;
    options.merge_keys = lib::MergeKeyPolicy::AsOrdinary;
    options.non_finite_float_policy = lib::NonFiniteFloatPolicy::PassThrough;
    options.with_snippet = false;
    options.null_as_string = true;
    options.ignore_binary_tag_for_string = true;
    options.budget = Some(budget());
    options
}

/// The parser's default budget, with the caps on size lifted.
fn budget() -> lib::Budget {
    // `Budget` is `#[non_exhaustive]` too.
    let mut budget = lib::Budget::default();
    budget.max_reader_input_bytes = None;
    budget.max_events = usize::MAX;
    budget.max_documents = usize::MAX;
    budget.max_nodes = usize::MAX;
    budget.max_total_scalar_bytes = usize::MAX;
    budget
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
/// Through the parser directly. Where it refuses, the document is read once more through the
/// parser, with [`Lenient`] around it: a null where a list, a map or a struct is asked for is
/// an empty one, which is what YAML files here have always meant by `links:` with nothing after
/// it, or by a document that is only `---`. Everything else is the parser's own reading, so
/// both reads agree on every scalar, and the second read's error is the one reported: it is
/// the parser's, with its position, and it is about what is wrong once the nulls are not.
pub(super) fn from_str<'de, T>(text: &'de str) -> Result<T, Error>
where
    T: Deserialize<'de>,
{
    match lib::from_str_with_options(text, options()) {
        Ok(value) => Ok(value),
        Err(_) => lib::with_deserializer_from_str_with_options(text, options(), |deserializer| {
            T::deserialize(Lenient(deserializer))
        })
        .map_err(|error| Error::read(error, text)),
    }
}

pub(super) fn from_slice<'de, T>(bytes: &'de [u8]) -> Result<T, Error>
where
    T: Deserialize<'de>,
{
    match std::str::from_utf8(bytes) {
        Ok(text) => from_str(text),
        // Not UTF-8, so no position in it is a character's: the parser's own error, no offset.
        Err(_) => lib::from_slice_with_options(bytes, options())
            .map_err(|error| Error::Read(Box::new(error), None)),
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
        out.push(document.map_err(|error| Error::read(error, text)));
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

/// Mask comments, flow sequence delimiters and selected top-level fields in a
/// YAML mapping. Keep byte offsets and line endings for diagnostics and edits.
/// Returns None for non-mappings and malformed input so callers scanning plain
/// text can retain their original reading.
///
/// Only the scanner knows whether a hash starts a comment, or brackets delimit
/// a collection. In particular neither is syntax inside a block scalar.
pub fn mask_syntax(text: &str, excluded: &[&str]) -> Option<String> {
    use lib::granit_parser::{Event, Parser};
    let mut bytes = text.as_bytes().to_vec();
    let mut depth = 0usize;
    let mut mapping = false;
    let mut key = true;
    let mut skip = false;
    for event in Parser::new_from_str(text) {
        let (event, span) = event.ok()?;
        let syntax = matches!(
            event,
            Event::Comment { .. } | Event::SequenceStart { .. } | Event::SequenceEnd { .. }
        );
        match &event {
            Event::Comment { .. } => {}
            Event::SequenceEnd { .. } | Event::MappingEnd { .. } => {
                depth = depth.checked_sub(1)?;
            }
            Event::Scalar { .. }
            | Event::Alias { .. }
            | Event::SequenceStart { .. }
            | Event::MappingStart { .. } => {
                if depth == 0 {
                    if mapping || !matches!(event, Event::MappingStart { .. }) {
                        return None;
                    }
                    mapping = true;
                } else if depth == 1 {
                    // A nested collection consumes one key/value position in
                    // the root, regardless of how many descendants it has.
                    if key {
                        skip = matches!(&event, Event::Scalar { value, .. } if excluded.contains(&value.as_ref()));
                    }
                    key = !key;
                }
                if matches!(
                    event,
                    Event::SequenceStart { .. } | Event::MappingStart { .. }
                ) {
                    depth += 1;
                }
            }
            _ => continue,
        }
        if skip || syntax {
            for byte in bytes.get_mut(span.byte_range()?)? {
                if !matches!(*byte, b'\r' | b'\n') {
                    *byte = b' ';
                }
            }
        }
    }
    if !mapping {
        return None;
    }
    String::from_utf8(bytes).ok()
}
