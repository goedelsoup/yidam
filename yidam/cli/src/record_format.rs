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
//! What a later yidam adds without a new format shows as a key this binary does not know (#3282).
//! The file is read, and [`UnknownKeys`] is why it is not rewritten. 0.39.0 asks that of
//! `tonpa.lock`, `index.lock`, the lint baseline and `consumption.json`, and not of a phase
//! record. Its `phase run` drops such a key from one (#3431).
//!
//! The number is read on its own, before the record. A later format may change the type of any
//! other field, and the answer has to survive that. It may also give the second of the number's
//! two names, `format_version` and `format`, to a field of any type.
//!
//! [`crate::newer::explain`] puts the release to install in front, where the corpus's pin names
//! one. It cannot be read here, because a record does not say which corpus it belongs to.
//!
//! # A file with no number
//!
//! `tonpa.lock` and the lint baseline are read for a number, and no yidam writes one yet (#3287).
//! 0.39.0 refuses to rewrite either where it holds a key it does not know, so a format 1 stated in
//! one would stop everybody still on that release. Format 2 is the first that will be written.
//!
//! - No number is format 1, and never an error. An older yidam drops the key.
//! - [`later_yaml`] and [`later_toml`] refuse a later number, before the file is parsed.
//! - A rewrite drops a stated 1, which says no more than its absence. [`says_format`] is why
//!   [`UnknownKeys`] does not stop it.

use std::collections::BTreeSet;

use serde::de::{DeserializeOwned, IgnoredAny};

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
    /// The file, as a reader would name it.
    file: String,
    /// Each as a path, `package.mirror`, once however many entries hold it.
    keys: BTreeSet<String>,
}

impl UnknownKeys {
    pub(crate) fn new(file: impl Into<String>) -> Self {
        Self {
            file: file.into(),
            keys: BTreeSet::new(),
        }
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

/// The number a record states, under either name the records use. Each is read on its own, so a
/// later format may give the other name to a field of any type.
#[derive(serde::Deserialize)]
struct Stated {
    #[serde(default)]
    format_version: Number,
    #[serde(default)]
    format: Number,
}

impl Stated {
    fn number(self) -> Option<u64> {
        self.format_version.0.or(self.format.0)
    }
}

/// The format a field states, or `None` where it holds something else (#3336).
///
/// yidam writes a format as a whole number from 0. Any other number is read so that one above
/// the format this binary has is still newer:
///
/// - a fraction counts as the next whole number. Where that is the format this binary has, the
///   record's own parse refuses it;
/// - a number past `u64` counts as the largest;
/// - a negative number is no format, and neither is `.nan`.
#[derive(Default)]
struct Number(Option<u64>);

impl<'de> serde::Deserialize<'de> for Number {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        deserializer.deserialize_any(AnyField).map(Self)
    }
}

/// Takes a field of any type, so that none fails the record it is in.
struct AnyField;

impl<'de> serde::de::Visitor<'de> for AnyField {
    type Value = Option<u64>;

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("any value")
    }
    fn visit_u64<E>(self, n: u64) -> Result<Self::Value, E> {
        Ok(Some(n))
    }
    fn visit_u128<E>(self, n: u128) -> Result<Self::Value, E> {
        Ok(Some(u64::try_from(n).unwrap_or(u64::MAX)))
    }
    fn visit_i64<E>(self, n: i64) -> Result<Self::Value, E> {
        Ok(u64::try_from(n).ok())
    }
    fn visit_i128<E>(self, n: i128) -> Result<Self::Value, E> {
        Ok((n >= 0).then(|| u64::try_from(n).unwrap_or(u64::MAX)))
    }
    fn visit_f64<E>(self, n: f64) -> Result<Self::Value, E> {
        // The cast stops at `u64::MAX`.
        Ok((n >= 0.0).then(|| n.ceil() as u64))
    }
    fn visit_bool<E>(self, _: bool) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_str<E>(self, _: &str) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_bytes<E>(self, _: &[u8]) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_unit<E>(self) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_none<E>(self) -> Result<Self::Value, E> {
        Ok(None)
    }
    fn visit_some<D: serde::Deserializer<'de>>(self, held: D) -> Result<Self::Value, D::Error> {
        held.deserialize_any(self)
    }
    fn visit_seq<A: serde::de::SeqAccess<'de>>(self, held: A) -> Result<Self::Value, A::Error> {
        IgnoredAny.visit_seq(held).map(|_| None)
    }
    fn visit_map<A: serde::de::MapAccess<'de>>(self, held: A) -> Result<Self::Value, A::Error> {
        IgnoredAny.visit_map(held).map(|_| None)
    }
    fn visit_enum<A: serde::de::EnumAccess<'de>>(self, held: A) -> Result<Self::Value, A::Error> {
        IgnoredAny.visit_enum(held).map(|_| None)
    }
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

/// Refuse a YAML file that states a later format than `reads`, where it may state none (#3287).
///
/// Anything else is for the file's own parse to answer: no number, one that is not later, and text
/// that is not YAML.
pub(crate) fn later_yaml(file: &str, text: &str, reads: u32) -> Result<(), Newer> {
    let stated: Option<Stated> = yidam_core::yaml::from_str(text).ok();
    later(file, reads, stated.and_then(Stated::number)).map_or(Ok(()), Err)
}

/// [`later_yaml`], for a file in TOML.
pub(crate) fn later_toml(file: &str, text: &str, reads: u32) -> Result<(), Newer> {
    let stated: Option<Stated> = toml::from_str(text).ok();
    later(file, reads, stated.and_then(Stated::number)).map_or(Ok(()), Err)
}

/// Whether the key `name` states the format `reads`, and holds nothing a rewrite could lose.
pub(crate) fn says_format(name: &str, value: &impl serde::Serialize, reads: u32) -> bool {
    let number = |v| serde_json::from_value::<Number>(v).ok()?.0;
    let stated = || serde_json::to_value(value).ok().and_then(number);
    names_of::<Stated>().contains(&name) && stated() == Some(u64::from(reads))
}

/// The one comparison: a number above `reads` is a later yidam's.
fn later(file: &str, reads: u32, found: Option<u64>) -> Option<Newer> {
    let found = found.filter(|found| *found > u64::from(reads))?;
    Some(Newer {
        file: file.to_string(),
        found,
        reads,
    })
}

fn answer<T>(
    file: &str,
    reads: u32,
    stated: Option<Stated>,
    parse: impl FnOnce() -> anyhow::Result<T>,
) -> Answer<T> {
    let found = stated.and_then(Stated::number);
    if let Some(newer) = later(file, reads, found) {
        return Answer::Newer(newer);
    }
    match found {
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

    /// #3336: a later format may give the other name to a field of any type.
    #[test]
    fn a_name_that_holds_no_number_does_not_hide_the_other() {
        let newer = |a| matches!(a, Answer::Newer(n) if n.found == 3);
        for (other_yaml, other_json) in [
            ("pdf", r#""pdf""#),
            ("'9'", r#""9""#),
            ("true", "true"),
            ("~", "null"),
            ("[1, 2]", "[1,2]"),
            ("{of: 1}", r#"{"of":1}"#),
            ("-9", "-9"),
        ] {
            for (number, other) in [("format_version", "format"), ("format", "format_version")] {
                both(
                    &format!("{number}: 3\n{other}: {other_yaml}\n"),
                    &format!(r#"{{"{number}":3,"{other}":{other_json}}}"#),
                    newer,
                );
            }
        }
        for other in ["!of 1", "!of pdf", ".nan", "-.inf"] {
            let read: Answer<Record> =
                yaml("r", &format!("format: {other}\nformat_version: 3\n"), 2);
            assert!(newer(read), "{other}");
        }
        both(
            "format_version: 2\nformat: pdf\nname: a\n",
            r#"{"format_version":2,"format":"pdf","name":"a"}"#,
            |a| matches!(a, Answer::Current(_)),
        );
    }

    /// No yidam writes one of these. Read as an earlier record or a damaged one, it would be
    /// written over.
    #[test]
    fn a_number_above_the_format_read_is_newer_whatever_its_form() {
        for (number, stated) in [
            ("2.5", 3),
            ("3.0", 3),
            ("18446744073709551615", u64::MAX),
            ("18446744073709551616", u64::MAX),
            ("99999999999999999999999999999999999999999999", u64::MAX),
            ("1.0e+300", u64::MAX),
        ] {
            both(
                &format!("format_version: {number}\n"),
                &format!(r#"{{"format_version":{number}}}"#),
                |a| matches!(a, Answer::Newer(n) if n.found == stated),
            );
        }
        let endless: Answer<Record> = yaml("r", "format: .inf\n", 2);
        assert!(matches!(endless, Answer::Newer(_)));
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
        both(
            "format_version: later\nformat: pdf\nname: a\n",
            r#"{"format_version":"later","format":"pdf","name":"a"}"#,
            unreadable,
        );
        both(
            "format_version: -3\nname: a\n",
            r#"{"format_version":-3,"name":"a"}"#,
            unreadable,
        );
        both("[: no", "{no", unreadable);
    }

    /// #3287: only a later number is refused, in either encoding and whatever else the file holds.
    #[test]
    fn a_file_that_may_state_no_format_is_refused_only_for_a_later_one() {
        #[track_caller]
        fn found(yaml_text: &str, toml_text: &str, is: Option<u64>) {
            let of = |r: Result<(), Newer>| r.err().map(|n| n.found);
            assert_eq!(of(later_yaml("f", yaml_text, 1)), is, "{yaml_text}");
            assert_eq!(of(later_toml("f", toml_text, 1)), is, "{toml_text}");
        }
        found("", "", None);
        found("name: a\n", "name = 'a'\n", None);
        found("[: no", "[no", None);
        for (stated, is) in [
            ("0", None),
            ("1", None),
            ("-3", None),
            ("2", Some(2)),
            ("1.5", Some(2)),
            ("'9'", None),
            ("[9]", None),
            ("2027-01-01T00:00:00Z", None),
        ] {
            for key in ["format_version", "format"] {
                let (yaml_text, toml_text) =
                    (format!("{key}: {stated}\n"), format!("{key} = {stated}\n"));
                found(&yaml_text, &toml_text, is);
            }
        }
        found(
            "format: pdf\nformat_version: 2\nname: [a]\n",
            "format = 'pdf'\nformat_version = 2\nname = ['a']\n",
            Some(2),
        );
    }

    /// A key is left out of [`UnknownKeys`] only for what its absence says too.
    #[test]
    fn only_the_format_read_is_no_unknown_key() {
        let says = |name: &str, text: &str| {
            let value: toml::Value = toml::from_str::<toml::Table>(&format!("v = {text}"))
                .unwrap()
                .remove("v")
                .unwrap();
            says_format(name, &value, 1)
        };
        assert!(says("format_version", "1") && says("format", "1"));
        assert!(!says("version", "1"));
        for other in ["0", "2", "'1'", "'pdf'", "[1]", "{ of = 1 }", "true"] {
            assert!(!says("format", other), "{other}");
        }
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
