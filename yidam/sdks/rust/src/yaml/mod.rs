//! YAML as yidam reads and writes it: one tree type and the functions around it.
//!
//! Every `.ont.yml`, corpus node, receipt and frontmatter block goes through this module,
//! in this crate and in the CLI. Nothing outside it names a YAML library, so the parser
//! underneath was replaced in one place (#991), `serde_yaml_ng` by `serde-saphyr`, and the
//! next can be too. `yaml_facade` in the CLI's gates holds that line.
//!
//! The tree is [`Value`], with [`Mapping`] and [`Number`]. Three properties are relied on
//! and are why this is not `serde_json::Value`:
//!
//! - a mapping key may be any value (`2024:`, `true:`, `? [a, b]`), not only a string;
//! - a mapping keeps the order its keys were written in, and writes them back in it;
//! - a number may be `.inf` or `.nan`, so a file holding one can be read and reported.
//!
//! [`Number`]'s text and the hashing of [`Value`] and [`Mapping`] follow `serde_yaml`
//! (MIT OR Apache-2.0), which every stored file was written with before #991.
//!
//! # Outside the crate's compatibility promise
//!
//! This module is the `yidam` CLI's own library. It is published in `yidam-core` because the
//! CLI's publish to crates.io needs it there. It is `#[doc(hidden)]`, the crate's semver check
//! does not read it, and any release may change or remove anything in it (since 0.27.0).
//! `VERSIONING.md`, Layer 2, has the rule.

mod backend;
mod convert;
mod lenient;
pub mod mapping;
mod number;
#[cfg(test)]
mod tests;
mod value;

pub use backend::mask_syntax;
pub use mapping::Mapping;
pub use number::Number;
pub use value::{Index, Sequence, Tag, TaggedValue, Value};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fmt::{self, Debug, Display};

/// Reads one YAML document from text.
///
/// # Errors
///
/// When the text is not YAML, holds more than one document, or does not have the shape `T`
/// asks for.
pub fn from_str<'de, T>(text: &'de str) -> Result<T, Error>
where
    T: Deserialize<'de>,
{
    backend::from_str(text).map_err(Error::new)
}

/// Reads one YAML document from bytes.
///
/// # Errors
///
/// As [`from_str`], and when the bytes are not UTF-8.
pub fn from_slice<'de, T>(bytes: &'de [u8]) -> Result<T, Error>
where
    T: Deserialize<'de>,
{
    backend::from_slice(bytes).map_err(Error::new)
}

/// Writes a value as one YAML document.
///
/// # Errors
///
/// When `T`'s `Serialize` fails, or produces something YAML cannot hold.
pub fn to_string<T>(value: &T) -> Result<String, Error>
where
    T: ?Sized + Serialize,
{
    backend::to_string(value).map_err(Error::new)
}

/// Turns any serializable value into a [`Value`], without going through text.
///
/// # Errors
///
/// When `T`'s `Serialize` fails.
pub fn to_value<T>(value: T) -> Result<Value, Error>
where
    T: Serialize,
{
    backend::to_value(value).map_err(Error::new)
}

/// Reads a `T` out of a [`Value`], without going through text.
///
/// # Errors
///
/// When the value does not have the shape `T` asks for.
pub fn from_value<T>(value: Value) -> Result<T, Error>
where
    T: DeserializeOwned,
{
    backend::from_value(value).map_err(Error::new)
}

/// Every document of a `---`-separated stream, in order, each read as a [`Value`].
///
/// The stream ends at the first document that does not read: that `Err` is the last item.
/// What follows a broken document cannot be trusted, so it is not offered. Empty text is
/// one document, null, as it is for [`from_str`]. A document that is only null between
/// others (`---` followed by `---`) is not yielded.
pub fn documents(text: &str) -> impl Iterator<Item = Result<Value, Error>> + '_ {
    let mut failed = false;
    backend::documents(text).map_while(move |document| {
        if failed {
            return None;
        }
        failed = document.is_err();
        Some(document.map_err(Error::new))
    })
}

/// Why YAML could not be read or written.
///
/// It prints as the parser's own message, position included when there is one:
/// `unclosed quote at line 2, column 8`.
pub struct Error {
    inner: backend::Error,
}

impl Error {
    fn new(inner: backend::Error) -> Self {
        Self { inner }
    }

    /// Where in the input the error is, when the parser knows.
    pub fn location(&self) -> Option<Location> {
        let (index, line, column) = backend::location(&self.inner)?;
        Some(Location {
            index,
            line,
            column,
        })
    }
}

impl Display for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        Display::fmt(&self.inner, formatter)
    }
}

impl Debug for Error {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        Debug::fmt(&self.inner, formatter)
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.inner.source()
    }
}

/// A position in YAML text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Location {
    index: usize,
    line: usize,
    column: usize,
}

impl Location {
    /// The byte offset, from zero.
    pub fn index(&self) -> usize {
        self.index
    }

    /// The line, from one.
    pub fn line(&self) -> usize {
        self.line
    }

    /// The column, from one.
    pub fn column(&self) -> usize {
        self.column
    }
}

mod private {
    use super::Value;

    /// Closes [`super::Index`] and [`super::mapping::Index`] to the types this module names.
    pub trait Sealed {}
    impl Sealed for usize {}
    impl Sealed for str {}
    impl Sealed for String {}
    impl Sealed for Value {}
    impl<T> Sealed for &T where T: ?Sized + Sealed {}
}
