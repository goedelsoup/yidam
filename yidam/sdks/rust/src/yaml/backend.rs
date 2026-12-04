//! The YAML parser and emitter under [`super`], and the only file that names them.
//!
//! Everything else in this crate and in the CLI reads and writes YAML through the functions
//! of `yaml`, which call these. Replacing the parser (#991) is a change to this file.

use super::{Mapping, Number, Tag, TaggedValue, Value};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_yaml_ng as lib;

/// The backend's error. `yaml::Error` wraps one and shows its text unchanged.
pub(super) type Error = lib::Error;

/// Byte offset, line and column of an error, where the backend knows them.
pub(super) fn location(error: &Error) -> Option<(usize, usize, usize)> {
    let at = error.location()?;
    Some((at.index(), at.line(), at.column()))
}

pub(super) fn from_str<'de, T>(text: &'de str) -> Result<T, Error>
where
    T: Deserialize<'de>,
{
    lib::from_str(text)
}

pub(super) fn from_slice<'de, T>(bytes: &'de [u8]) -> Result<T, Error>
where
    T: Deserialize<'de>,
{
    lib::from_slice(bytes)
}

pub(super) fn to_string<T>(value: &T) -> Result<String, Error>
where
    T: ?Sized + Serialize,
{
    lib::to_string(value)
}

/// Each document of a stream, read on demand.
pub(super) fn documents(text: &str) -> impl Iterator<Item = Result<Value, Error>> + '_ {
    lib::Deserializer::from_str(text).map(Value::deserialize)
}

/// Through the backend's own tree, so a struct becomes exactly the value it did before
/// this module existed.
pub(super) fn to_value<T>(value: T) -> Result<Value, Error>
where
    T: Serialize,
{
    lib::to_value(value).map(lift)
}

pub(super) fn from_value<T>(value: Value) -> Result<T, Error>
where
    T: DeserializeOwned,
{
    lib::from_value(lower(value))
}

/// The backend's tree as this crate's.
pub(super) fn lift(value: lib::Value) -> Value {
    match value {
        lib::Value::Null => Value::Null,
        lib::Value::Bool(b) => Value::Bool(b),
        lib::Value::Number(n) => Value::Number(lift_number(&n)),
        lib::Value::String(s) => Value::String(s),
        lib::Value::Sequence(seq) => Value::Sequence(seq.into_iter().map(lift).collect()),
        lib::Value::Mapping(map) => Value::Mapping(
            map.into_iter()
                .map(|(k, v)| (lift(k), lift(v)))
                .collect::<Mapping>(),
        ),
        lib::Value::Tagged(tagged) => Value::Tagged(Box::new(TaggedValue {
            tag: Tag::new(tagged.tag.to_string()),
            value: lift(tagged.value),
        })),
    }
}

fn lift_number(n: &lib::Number) -> Number {
    if let Some(u) = n.as_u64() {
        Number::from(u)
    } else if let Some(i) = n.as_i64() {
        Number::from(i)
    } else {
        Number::from(n.as_f64().unwrap_or(f64::NAN))
    }
}

/// This crate's tree as the backend's.
pub(super) fn lower(value: Value) -> lib::Value {
    match value {
        Value::Null => lib::Value::Null,
        Value::Bool(b) => lib::Value::Bool(b),
        Value::Number(n) => lib::Value::Number(lower_number(&n)),
        Value::String(s) => lib::Value::String(s),
        Value::Sequence(seq) => lib::Value::Sequence(seq.into_iter().map(lower).collect()),
        Value::Mapping(map) => lib::Value::Mapping(
            map.into_iter()
                .map(|(k, v)| (lower(k), lower(v)))
                .collect::<lib::Mapping>(),
        ),
        Value::Tagged(tagged) => lib::Value::Tagged(Box::new(lib::value::TaggedValue {
            tag: lib::value::Tag::new(tagged.tag.to_string()),
            value: lower(tagged.value),
        })),
    }
}

fn lower_number(n: &Number) -> lib::Number {
    if let Some(u) = n.as_u64() {
        lib::Number::from(u)
    } else if let Some(i) = n.as_i64() {
        lib::Number::from(i)
    } else {
        lib::Number::from(n.as_f64().unwrap_or(f64::NAN))
    }
}
