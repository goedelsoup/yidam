//! The format a record states, against the one this binary reads (#3280).
//!
//! yidam writes files that a later run, or another release, reads back. Each carries a number
//! that moves when an older reader would mis-read it. This is the one place that compares it.
//!
//! # A newer record is never rewritten
//!
//! A command that needs one stops, and says which format it found. One that lists many names
//! the record and goes on. Neither writes over it: the write would keep the fields this binary
//! knows and drop the rest.
//!
//! The number is read on its own, before the record. A later format may change the type of any
//! other field, and the answer has to survive that.
//!
//! [`crate::newer::explain`] puts the release to install in front, where the corpus's pin names
//! one. It cannot be read here, because a record does not say which corpus it belongs to.
//!
//! # A file with no number
//!
//! `tonpa.lock` and the lint baseline state no format, so what a later yidam added to one shows
//! only as a key this binary does not know (#3282). Those are read as before. [`UnknownKeys`] is
//! why one is not rewritten.

use std::collections::BTreeSet;

use serde::de::DeserializeOwned;

/// What a record's text is to this binary.
#[derive(Debug)]
pub(crate) enum Answer<T> {
    Current(T),
    /// An earlier format, by its number.
    Older(u64),
    /// A later format. Nothing may write over it.
    Newer(Newer),
    /// No record of any format this binary can name: it does not parse, or states no number.
    Unreadable(anyhow::Error),
}

/// A record a later yidam wrote. An error in itself, for a command that needs the record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Newer {
    /// The record, as a reader would name it.
    pub(crate) file: String,
    pub(crate) found: u64,
    pub(crate) reads: u32,
}

impl std::fmt::Display for Newer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{} is in format {}, and this yidam reads format {}: a later yidam wrote it, so it \
             is left as it is",
            self.file, self.found, self.reads
        )
    }
}

impl std::error::Error for Newer {}

/// Keys a file holds that this binary does not know, where writing the file would drop them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct UnknownKeys {
    file: &'static str,
    /// Each as a path, `package.mirror`, once however many entries hold it.
    keys: BTreeSet<String>,
}

impl UnknownKeys {
    pub(crate) fn new(file: &'static str) -> Self {
        let keys = BTreeSet::new();
        Self { file, keys }
    }

    /// Note each name in `held` that `T` does not take. `under` goes in front of it.
    pub(crate) fn note<'a, T: DeserializeOwned>(
        &mut self,
        under: &str,
        held: impl Iterator<Item = &'a str>,
    ) {
        let known = names_of::<T>();
        let unknown = held.filter(|name| !known.contains(name));
        self.keys
            .extend(unknown.map(|name| format!("{under}{name}")));
    }

    /// An error where any was noted.
    pub(crate) fn refuse(self) -> Result<(), Self> {
        match self.keys.is_empty() {
            true => Ok(()),
            false => Err(self),
        }
    }
}

impl std::fmt::Display for UnknownKeys {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let keys: Vec<String> = self.keys.iter().map(|k| format!("`{k}`")).collect();
        write!(
            f,
            "{} holds what this yidam does not know, and writing the file would drop it: {}. A \
             later yidam may have written it, so the file is left as it is",
            self.file,
            keys.join(", ")
        )
    }
}

impl std::error::Error for UnknownKeys {}

/// What `T`'s own `Deserialize` asks its input for: every field, and every alias of one.
pub(crate) fn names_of<T: DeserializeOwned>() -> Vec<&'static str> {
    use serde::de::{value::Error, Deserializer, Error as _, Visitor};
    struct Asked<'a>(&'a mut Vec<&'static str>);
    impl<'de> Deserializer<'de> for Asked<'_> {
        type Error = Error;
        fn deserialize_any<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Error> {
            Err(Error::custom("not a struct"))
        }
        fn deserialize_struct<V: Visitor<'de>>(
            self,
            _: &'static str,
            fields: &'static [&'static str],
            _: V,
        ) -> Result<V::Value, Error> {
            self.0.extend(fields);
            Err(Error::custom("asked"))
        }
        serde::forward_to_deserialize_any! {
            bool i8 i16 i32 i64 u8 u16 u32 u64 f32 f64 char str string bytes byte_buf option unit
            unit_struct newtype_struct seq tuple tuple_struct map enum identifier ignored_any
        }
    }
    let mut names = Vec::new();
    let asked = T::deserialize(Asked(&mut names));
    assert!(asked.is_err() && !names.is_empty(), "a struct with fields");
    names
}

impl<T> Answer<T> {
    /// The record, or why there is none, for a command that cannot go on without it.
    pub(crate) fn needed(self, file: &str) -> anyhow::Result<T> {
        match self {
            Self::Current(record) => Ok(record),
            Self::Older(found) => Err(anyhow::anyhow!(
                "{file} is in format {found}, which this yidam no longer reads"
            )),
            Self::Newer(newer) => Err(newer.into()),
            Self::Unreadable(why) => Err(why.context(format!("{file} does not parse"))),
        }
    }
}

/// The number a record states, under either name the records use. Both are read, so a later
/// format may add a field of the other name.
#[derive(serde::Deserialize)]
struct Stated {
    #[serde(default)]
    format_version: Option<u64>,
    #[serde(default)]
    format: Option<u64>,
}

/// Read `text` as YAML. `file` names it in an answer, and `reads` is the format this binary has.
pub(crate) fn yaml<T: DeserializeOwned>(file: &str, text: &str, reads: u32) -> Answer<T> {
    answer(file, reads, yidam_core::yaml::from_str(text).ok(), || {
        Ok(yidam_core::yaml::from_str(text)?)
    })
}

/// [`yaml`], for a record in JSON.
pub(crate) fn json<T: DeserializeOwned>(file: &str, text: &[u8], reads: u32) -> Answer<T> {
    answer(file, reads, serde_json::from_slice(text).ok(), || {
        Ok(serde_json::from_slice(text)?)
    })
}

fn answer<T>(
    file: &str,
    reads: u32,
    stated: Option<Stated>,
    parse: impl FnOnce() -> anyhow::Result<T>,
) -> Answer<T> {
    let found = stated.and_then(|s| s.format_version.or(s.format));
    match found {
        Some(found) if found > u64::from(reads) => Answer::Newer(Newer {
            file: file.to_string(),
            found,
            reads,
        }),
        Some(found) if found < u64::from(reads) => Answer::Older(found),
        Some(_) => parse().map_or_else(Answer::Unreadable, Answer::Current),
        // The parse says what is wrong, where anything is. A record that parses with no number
        // was written by no yidam.
        None => Answer::Unreadable(
            parse()
                .err()
                .unwrap_or_else(|| anyhow::anyhow!("it states no format")),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Debug, PartialEq, serde::Deserialize)]
    struct Record {
        name: String,
    }

    /// One body in both encodings, and what each is read as.
    #[track_caller]
    fn both(yaml_text: &str, json_text: &str, is: impl Fn(Answer<Record>) -> bool) {
        assert!(is(yaml("r", yaml_text, 2)), "{yaml_text}");
        assert!(is(json("r", json_text.as_bytes(), 2)), "{json_text}");
    }

    #[test]
    fn a_record_is_current_older_or_newer_by_its_number() {
        let current = |a| matches!(a, Answer::Current(Record { name }) if name == "a");
        both(
            "format_version: 2\nname: a\n",
            r#"{"format_version":2,"name":"a"}"#,
            current,
        );
        both(
            "format: 2\nname: a\n",
            r#"{"format":2,"name":"a"}"#,
            current,
        );
        both("format_version: 1\n", r#"{"format_version":1}"#, |a| {
            matches!(a, Answer::Older(1))
        });
        both(
            "format: 3\nname: a\n",
            r#"{"format":3,"name":"a"}"#,
            |a| matches!(a, Answer::Newer(n) if (n.found, n.reads) == (3, 2)),
        );
    }

    /// A later format may change any field but its number, or use the other name for something
    /// else.
    #[test]
    fn a_newer_record_is_known_by_its_number_alone() {
        let newer = |a| matches!(a, Answer::Newer(_));
        both(
            "format_version: 3\nname: [a]\n",
            r#"{"format_version":3,"name":["a"]}"#,
            newer,
        );
        both(
            "format_version: 3\nformat: 1\n",
            r#"{"format_version":3,"format":1}"#,
            newer,
        );
    }

    #[test]
    fn a_record_with_no_number_or_that_does_not_parse_is_unreadable() {
        let unreadable = |a| matches!(a, Answer::Unreadable(_));
        both("name: a\n", r#"{"name":"a"}"#, unreadable);
        both("format_version: 2\n", r#"{"format_version":2}"#, unreadable);
        both(
            "format_version: later\nname: a\n",
            r#"{"format_version":"later","name":"a"}"#,
            unreadable,
        );
        both("[: no", "{no", unreadable);
    }

    #[test]
    fn a_needed_record_is_an_error_that_names_the_file() {
        let said = |text: &str| {
            let read: Answer<Record> = yaml("some/file.yml", text, 2);
            format!("{:#}", read.needed("some/file.yml").unwrap_err())
        };
        for text in ["format: 3\n", "format: 1\n", "format: 2\n", "name: a\n"] {
            assert!(said(text).starts_with("some/file.yml "), "{}", said(text));
        }
        assert!(said("format: 3\n").contains("in format 3, and this yidam reads format 2"));
    }
}
