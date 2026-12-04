//! The other names a node or a class declares (RFC-0076).
//!
//! A node's `label:` is one spelling. `aliases:` lists the others — a former name, an
//! abbreviation, a variant — and a class may name properties whose values are names too, in
//! `alias_properties:`. This module reads both into one list. It does not judge: an entry that
//! cannot be read is dropped and handed back as an [`AliasFault`], and whether two good entries
//! collide, or one repeats the label, is a question about the corpus that the caller answers.
//!
//! Each name is kept exactly as written. How two names are compared is the caller's rule, not
//! this contract's: the CLI compares them with the fold its label checks use (#1911).

use crate::corpus::CorpusInstance;
use crate::yaml::{Mapping, Value};
use std::fmt;

/// What kind of other name an entry is, when it says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AliasKind {
    /// A name the thing used to have.
    Former,
    /// A shortened form of the label.
    Abbreviation,
}

impl AliasKind {
    /// Every kind, in the order the RFC lists them.
    pub const ALL: [AliasKind; 2] = [AliasKind::Former, AliasKind::Abbreviation];

    /// The word an entry writes for this kind.
    pub fn as_str(self) -> &'static str {
        match self {
            AliasKind::Former => "former",
            AliasKind::Abbreviation => "abbreviation",
        }
    }

    /// The kind `word` names, or `None` for any other word.
    pub fn from_word(word: &str) -> Option<AliasKind> {
        AliasKind::ALL.into_iter().find(|k| k.as_str() == word)
    }
}

/// One other name, as written, with where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alias {
    /// The spelling, exactly as the entry wrote it.
    pub name: String,
    /// The entry's `kind:`, if it wrote one.
    pub kind: Option<AliasKind>,
    /// The `alias_properties:` property the name was read from, or `None` for `aliases:`.
    pub property: Option<String>,
}

impl Alias {
    /// This alias as one JSON object, the cross-language form of the contract.
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "name": self.name,
            "kind": self.kind.map(AliasKind::as_str),
            "property": self.property,
        })
    }
}

/// Why an entry, or the whole `aliases:` key, could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AliasFault {
    /// `aliases:` is not a list. Carries the shape it is.
    NotAList(&'static str),
    /// An `aliases:` entry is neither a string nor a mapping. Carries the shape it is.
    NotAnEntry(&'static str),
    /// A mapping entry has no `name:`.
    NameMissing,
    /// A mapping entry's `name:` is not a string. Carries the shape it is.
    NameNotAString(&'static str),
    /// The name is empty, or `White_Space` alone.
    NameEmpty,
    /// A mapping entry's `kind:` is not one of [`AliasKind::ALL`]. Carries it as written.
    KindUnknown(String),
    /// A mapping entry writes a key other than `name` and `kind`.
    UnknownKey(String),
    /// An `alias_properties:` property's value, or an entry of it, is not a string. Carries
    /// the shape it is.
    NotAString(&'static str),
}

impl fmt::Display for AliasFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AliasFault::NotAList(shape) => write!(f, "is {shape}, not a list"),
            AliasFault::NotAnEntry(shape) => {
                write!(f, "is {shape}, not a string or a `{{name, kind}}` mapping")
            }
            AliasFault::NameMissing => write!(f, "has no `name:`"),
            AliasFault::NameNotAString(shape) => write!(f, "has a `name:` that is {shape}"),
            AliasFault::NameEmpty => write!(f, "has an empty name"),
            AliasFault::KindUnknown(kind) => write!(
                f,
                "has `kind: {kind}`; a kind is `former` or `abbreviation`, or is left out"
            ),
            AliasFault::UnknownKey(key) => {
                write!(
                    f,
                    "writes `{key}:`; an entry writes only `name:` and `kind:`"
                )
            }
            AliasFault::NotAString(shape) => write!(f, "is {shape}, not a string"),
        }
    }
}

/// One entry's reading: where it was, and the alias or the reason it is not one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AliasVerdict {
    /// The `alias_properties:` property the entry is under, or `None` for `aliases:`.
    pub property: Option<String>,
    /// The entry's position in its list, or `None` when the value was not a list — the
    /// whole `aliases:` key, or a property holding one string.
    pub index: Option<usize>,
    pub judgement: Result<Alias, AliasFault>,
}

/// The shape of a YAML value, for a fault message.
pub fn shape(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "a boolean",
        Value::Number(_) => "a number",
        Value::String(_) => "a string",
        Value::Sequence(_) => "a list",
        Value::Mapping(_) => "a mapping",
        Value::Tagged(_) => "a tagged value",
    }
}

fn named(name: &str, kind: Option<AliasKind>, property: Option<&str>) -> Result<Alias, AliasFault> {
    if name.chars().all(char::is_whitespace) {
        return Err(AliasFault::NameEmpty);
    }
    Ok(Alias {
        name: name.to_string(),
        kind,
        property: property.map(str::to_string),
    })
}

fn entry(v: &Value) -> Result<Alias, AliasFault> {
    let m = match v {
        Value::String(s) => return named(s, None, None),
        Value::Mapping(m) => m,
        other => return Err(AliasFault::NotAnEntry(shape(other))),
    };
    for k in m.keys() {
        match k.as_str() {
            Some("name" | "kind") => {}
            Some(other) => return Err(AliasFault::UnknownKey(other.to_string())),
            None => return Err(AliasFault::UnknownKey(written(k))),
        }
    }
    let kind = match m.get("kind") {
        None | Some(Value::Null) => None,
        Some(Value::String(word)) => match AliasKind::from_word(word) {
            Some(kind) => Some(kind),
            None => return Err(AliasFault::KindUnknown(word.clone())),
        },
        Some(other) => return Err(AliasFault::KindUnknown(written(other))),
    };
    match m.get("name") {
        None | Some(Value::Null) => Err(AliasFault::NameMissing),
        Some(Value::String(s)) => named(s, kind, None),
        Some(other) => Err(AliasFault::NameNotAString(shape(other))),
    }
}

/// A scalar as its YAML text, for a fault that quotes what was written.
fn written(v: &Value) -> String {
    crate::yaml::to_string(v)
        .map(|s| s.trim_end().to_string())
        .unwrap_or_default()
}

/// Every entry of `aliases` and of the named `properties`, read: the alias, or why not.
///
/// `aliases` is the document's top-level `aliases:` value and `properties` its `properties:`
/// mapping; `alias_properties` is the list of property names the class declared, already
/// resolved. A null or absent value is no entries. Order is the document's: `aliases:` first,
/// then each property in `alias_properties` order.
pub fn alias_verdicts(
    aliases: Option<&Value>,
    properties: Option<&Mapping>,
    alias_properties: &[String],
) -> Vec<AliasVerdict> {
    let mut out = Vec::new();
    match aliases {
        None | Some(Value::Null) => {}
        Some(Value::Sequence(entries)) => {
            for (index, v) in entries.iter().enumerate() {
                out.push(AliasVerdict {
                    property: None,
                    index: Some(index),
                    judgement: entry(v),
                });
            }
        }
        Some(other) => out.push(AliasVerdict {
            property: None,
            index: None,
            judgement: Err(AliasFault::NotAList(shape(other))),
        }),
    }
    for property in alias_properties {
        let verdict = |index, judgement| AliasVerdict {
            property: Some(property.clone()),
            index,
            judgement,
        };
        let from = |v: &Value| match v {
            Value::String(s) => named(s, None, Some(property)),
            other => Err(AliasFault::NotAString(shape(other))),
        };
        match properties.and_then(|p| p.get(property.as_str())) {
            None | Some(Value::Null) => {}
            Some(Value::Sequence(entries)) => {
                for (index, v) in entries.iter().enumerate() {
                    out.push(verdict(Some(index), from(v)));
                }
            }
            Some(v) => out.push(verdict(None, from(v))),
        }
    }
    out
}

/// The aliases `instance` declares: its own `aliases:`, then the values of the properties its
/// class names in `alias_properties:`. An entry that cannot be read is left out; ask
/// [`alias_verdicts`] for why.
///
/// Two equal entries are both kept, and so is one equal to the label. Those are findings
/// about the node, and a reader that dropped them would hide them.
pub fn read_aliases(instance: &CorpusInstance, alias_properties: &[String]) -> Vec<Alias> {
    alias_verdicts(
        instance.extra.get("aliases"),
        instance.properties.as_ref(),
        alias_properties,
    )
    .into_iter()
    .filter_map(|v| v.judgement.ok())
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(text: &str) -> CorpusInstance {
        crate::corpus::parse_instance(text)
    }

    #[test]
    fn a_string_and_a_mapping_are_both_entries() {
        let got = read_aliases(
            &doc("label: X\naliases:\n  - UAW\n  - {name: United Auto Workers, kind: former}\n"),
            &[],
        );
        assert_eq!(got.len(), 2);
        assert_eq!(got[0].kind, None);
        assert_eq!(got[1].kind, Some(AliasKind::Former));
        assert_eq!(got[1].name, "United Auto Workers");
    }

    #[test]
    fn a_bad_entry_is_dropped_and_its_fault_kept() {
        let i = doc("aliases:\n  - 3\n  - {name: A, kind: nickname}\n  - {kind: former}\n  - {name: B, note: x}\n  - ' '\n  - ok\n");
        let verdicts = alias_verdicts(i.extra.get("aliases"), None, &[]);
        let faults: Vec<_> = verdicts
            .iter()
            .filter_map(|v| v.judgement.clone().err())
            .collect();
        assert_eq!(
            faults,
            vec![
                AliasFault::NotAnEntry("a number"),
                AliasFault::KindUnknown("nickname".into()),
                AliasFault::NameMissing,
                AliasFault::UnknownKey("note".into()),
                AliasFault::NameEmpty,
            ]
        );
        assert_eq!(read_aliases(&i, &[]).len(), 1);
    }

    #[test]
    fn aliases_that_is_not_a_list_is_one_fault() {
        let i = doc("aliases: UAW\n");
        let verdicts = alias_verdicts(i.extra.get("aliases"), None, &[]);
        assert_eq!(verdicts.len(), 1);
        assert_eq!(verdicts[0].judgement, Err(AliasFault::NotAList("a string")));
    }

    #[test]
    fn alias_properties_are_read_after_aliases() {
        let i = doc("aliases: [A]\nproperties:\n  ticker: TKR\n  formerly: [B, 4]\n  other: C\n");
        let got = read_aliases(&i, &["formerly".into(), "ticker".into(), "absent".into()]);
        let names: Vec<_> = got
            .iter()
            .map(|a| (a.name.as_str(), a.property.as_deref()))
            .collect();
        assert_eq!(
            names,
            vec![
                ("A", None),
                ("B", Some("formerly")),
                ("TKR", Some("ticker"))
            ]
        );
    }

    #[test]
    fn duplicates_are_kept_for_the_caller() {
        let got = read_aliases(&doc("label: UAW\naliases: [UAW, UAW]\n"), &[]);
        assert_eq!(got.len(), 2);
        assert_eq!(got[0], got[1]);
    }
}
