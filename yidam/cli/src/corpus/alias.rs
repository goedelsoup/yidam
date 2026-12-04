//! The other names a node or a class goes by (RFC-0076), read against the class that governs
//! them.
//!
//! The reading of one entry is the SDK's: [`yidam_core::alias`] is a parity function, so every
//! language agrees on which entries are names. The SDK keeps each name as written. What is here
//! is the half that needs a class, and the comparison: which properties `alias_properties:` may
//! name, which entries an instance draws from them, and the faults judged across entries — an
//! alias that repeats the label, or one that repeats another alias. Two names are compared by
//! [`fold_label`], the fold the label checks use, so an alias and a label are one name exactly
//! when two labels would be.

use super::{Class, Node};
use serde_yaml::Value;
use std::fmt;
use yidam_core::alias::{alias_verdicts, shape, Alias, AliasFault, AliasKind, AliasVerdict};

// ── fold_label: #1911's function, copied ─────────────────────────────────────────────────────────
//
// Copied verbatim from `cmd/lint/checks/copies.rs` on #2081 (head 75c452df), the #1911 work,
// tests included. One edit: the doc's link to `label_shared`, a check not on this branch, is
// plain text. Replace this block, and its tests below, with a re-export of
// `crate::cmd::lint::checks::copies::fold_label` when #2081 lands: two copies of the fold are
// two answers to "is this the same name".

/// Prose punctuation that separates words and tells no two labels apart.
const SEPARATORS: &[char] = &[
    ',', ';', ':', '!', '"', '(', ')', '[', ']', '{', '}', '/', '_', '\u{201C}', '\u{201D}',
];

/// A full stop, an apostrophe, or a single quote: `.`, `'`, `‘`, `’`. Dropped, and not read as
/// a space, because inside a name it joins: `U.A.W.` is `UAW` and `O'Brien` is `OBrien`. This is
/// the rule RFC-0076 §2 states for an alias, and a label and an alias are compared by this one
/// function. Around a word, as a quote or a closing stop, dropping and spacing give one answer.
const DROPPED: &[char] = &['.', '\'', '\u{2018}', '\u{2019}'];

/// A hyphen or dash: `-`, `‐`, `‑`, `–`, `—`. Not U+2212, which is only ever a minus sign.
const HYPHENS: &[char] = &['-', '\u{2010}', '\u{2011}', '\u{2013}', '\u{2014}'];

/// A label as `label-shared` (#1911) compares it: lowercased, a full stop or apostrophe
/// dropped, and other prose punctuation and runs of whitespace read as one space.
///
/// **Keep by default, fold a short named set** (#1911). The obvious fold drops everything that
/// is not a letter or a digit, and measured over 11,372 instances in 19 corpora it invents four
/// pairs and finds none: two labels that differ only by `+` against `−`, and two that differ
/// only by a superscript. Those are opposite effects and different quantities, so a fold that
/// equates them reports the corpus's most careful distinctions as its duplicates. Every
/// character this function does not name is therefore kept:
///
/// - a letter or digit of any script, superscripts included;
/// - `+` and `−`, and a hyphen or dash that is not between two letters or digits, which is
///   where a sign sits;
/// - a `.` or `,` between two digits, so `1.5` is not `15`;
/// - every other symbol (`=`, `%`, `°`, `&`), and a `?`, so an open question (`? Label`) never
///   pairs with the node it asks about.
///
/// What is folded is what two people typing one name disagree about: case, the full stop after
/// `Inc` or inside an initialism, an apostrophe, a comma, straight against typographic quotes,
/// and a hyphen against a space inside a compound. A stop or apostrophe is dropped where the
/// rest become a space (see [`DROPPED`]), so `O'Brien` is `OBrien` and is not `O Brien`. No
/// Unicode normalisation is applied, so a composed and a decomposed accent are two labels; the
/// cost is a pair this check misses, never one it invents.
pub(crate) fn fold_label(label: &str) -> String {
    let chars: Vec<char> = label.to_lowercase().chars().collect();
    let around = |i: usize, is: fn(&char) -> bool| {
        i.checked_sub(1).and_then(|p| chars.get(p)).is_some_and(is)
            && chars.get(i + 1).is_some_and(is)
    };
    let mut out = String::with_capacity(label.len());
    for (i, &c) in chars.iter().enumerate() {
        let in_a_number = (c == '.' || c == ',') && around(i, |c| c.is_numeric());
        if DROPPED.contains(&c) && !in_a_number {
            continue;
        }
        let separates = if c.is_whitespace() {
            true
        } else if HYPHENS.contains(&c) {
            around(i, |c| c.is_alphanumeric())
        } else {
            SEPARATORS.contains(&c) && !in_a_number
        };
        if !separates {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with(' ') {
            out.push(' ');
        }
    }
    out.truncate(out.trim_end().len());
    out
}

/// Why one `alias_properties:` entry, or the whole key, does not name a property of names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AliasPropertyFault {
    /// `alias_properties:` is not a list. Carries the shape it is.
    NotAList(&'static str),
    /// An entry is not a non-empty string. Carries the shape it is.
    NotAName(&'static str),
    /// The class declares no property of this name.
    Undeclared(String),
    /// The property is neither `string` nor a `list` of `string`. Carries the type as the
    /// class wrote it.
    NotText { property: String, ty: String },
    /// The property is also `retrievable:`, so its values would reach an embedding twice.
    Retrievable(String),
}

impl fmt::Display for AliasPropertyFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAList(s) => write!(f, "is {s}, not a list of property names"),
            Self::NotAName(s) => write!(f, "is {s}, not a property name"),
            Self::Undeclared(p) => {
                write!(f, "names `{p}`, which the class does not declare")
            }
            Self::NotText { property, ty } => write!(
                f,
                "names `{property}`, whose type is `{ty}`; an alias property is `string` or a \
                 `list` of `string`"
            ),
            Self::Retrievable(p) => write!(
                f,
                "names `{p}`, which is also `retrievable:`; a property is one or the other"
            ),
        }
    }
}

/// One judged `alias_properties:` entry: its position, and the property or the fault.
pub struct AliasPropertyVerdict {
    /// `None` when the whole key is the fault.
    pub index: Option<usize>,
    pub judgement: Result<String, AliasPropertyFault>,
}

impl Class {
    /// Every `alias_properties:` entry, judged against the properties this class declares.
    pub fn alias_property_verdicts(&self) -> Vec<AliasPropertyVerdict> {
        let entries = match &self.alias_properties {
            None | Some(Value::Null) => return vec![],
            Some(Value::Sequence(entries)) => entries,
            Some(other) => {
                return vec![AliasPropertyVerdict {
                    index: None,
                    judgement: Err(AliasPropertyFault::NotAList(shape(other))),
                }];
            }
        };
        entries
            .iter()
            .enumerate()
            .map(|(index, entry)| AliasPropertyVerdict {
                index: Some(index),
                judgement: self.alias_property(entry),
            })
            .collect()
    }

    fn alias_property(&self, entry: &Value) -> Result<String, AliasPropertyFault> {
        let name = match entry {
            Value::String(s) if !s.trim().is_empty() => s,
            other => return Err(AliasPropertyFault::NotAName(shape(other))),
        };
        let Some(p) = self.properties.iter().find(|p| &p.name == name) else {
            return Err(AliasPropertyFault::Undeclared(name.clone()));
        };
        let text = p.r#type == "string" || (p.r#type == "list" && p.items == "string");
        if !text {
            let ty = if p.r#type == "list" && !p.items.is_empty() {
                format!("list of {}", p.items)
            } else {
                p.r#type.clone()
            };
            return Err(AliasPropertyFault::NotText {
                property: name.clone(),
                ty,
            });
        }
        if p.retrievable {
            return Err(AliasPropertyFault::Retrievable(name.clone()));
        }
        Ok(name.clone())
    }

    /// The properties an instance's aliases are read from: the `alias_properties:` entries
    /// that pass, each once, in the order written. An entry that fails is reported on the
    /// class and read from no instance.
    pub fn alias_sources(&self) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for v in self.alias_property_verdicts() {
            if let Ok(name) = v.judgement {
                if !out.contains(&name) {
                    out.push(name);
                }
            }
        }
        out
    }

    /// The class's own `aliases:`, each entry read.
    pub fn own_alias_verdicts(&self) -> Vec<AliasVerdict> {
        alias_verdicts(self.aliases.as_ref(), None, &[])
    }
}

impl Node {
    /// This node's alias entries, each read: its own `aliases:`, then the properties `class`
    /// names in `alias_properties:`. With no class, its own `aliases:` alone.
    pub fn alias_entries(&self, class: Option<&Class>) -> Vec<AliasVerdict> {
        let sources = class.map(Class::alias_sources).unwrap_or_default();
        alias_verdicts(
            self.inst.extra.get("aliases"),
            self.inst.properties.as_ref(),
            &sources,
        )
    }
}

/// Where an entry is, as a finding names it: `aliases[2]`, `aliases`, `properties.ticker`,
/// `properties.formerly[1]`.
pub fn alias_place(v: &AliasVerdict) -> String {
    let base = match &v.property {
        Some(p) => format!("properties.{p}"),
        None => "aliases".to_string(),
    };
    match v.index {
        Some(i) => format!("{base}[{i}]"),
        None => base,
    }
}

/// A fault judged across entries rather than within one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AliasClash {
    /// The alias folds to nothing: it is punctuation alone.
    FoldsToNothing,
    /// The alias is the label, once folded.
    EqualsLabel(String),
    /// The alias is the class's own name, once folded.
    EqualsName(String),
    /// The alias repeats an earlier entry, once folded. Carries where that entry is.
    Repeats(String),
}

impl fmt::Display for AliasClash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FoldsToNothing => write!(f, "is punctuation alone, so it names nothing"),
            Self::EqualsLabel(l) => write!(f, "is the label `{l}` once case and punctuation fold"),
            Self::EqualsName(n) => {
                write!(f, "is the class name `{n}` once case and punctuation fold")
            }
            Self::Repeats(at) => write!(f, "repeats `{at}` once case and punctuation fold"),
        }
    }
}

/// What a finding says about one entry: a fault in the entry, or a clash with another name.
pub enum AliasFinding {
    Entry(AliasFault),
    Clash(AliasClash),
}

impl fmt::Display for AliasFinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Entry(fault) => fault.fmt(f),
            Self::Clash(clash) => clash.fmt(f),
        }
    }
}

/// One entry, judged: an alias that names something, or what is wrong with it.
pub enum Judged {
    /// A readable alias that adds a name: the kind `alias-collides` compares.
    Kept(KeptAlias),
    /// Where the entry is, its name as written when it is readable, and the finding.
    Found(String, Option<String>, AliasFinding),
}

/// An alias that passed every rule [`alias_findings`] applies, with its fold.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptAlias {
    /// Where it is, as [`alias_place`] names it.
    pub place: String,
    /// The name as written.
    pub name: String,
    /// The name as [`fold_label`] compares it. Never empty.
    pub folded: String,
    /// The entry's `kind:`, when it wrote one.
    pub kind: Option<AliasKind>,
}

impl KeptAlias {
    /// This alias as a read serves it (RFC-0076 §5): `{"name": …}`, with `"kind"` when the
    /// entry wrote one. The name is as written, never folded. Where the entry came from is not
    /// served: a reader asks what the thing is called, not which key said so.
    pub fn to_json(&self) -> serde_json::Value {
        let mut out = serde_json::Map::new();
        out.insert("name".into(), self.name.clone().into());
        if let Some(kind) = self.kind {
            out.insert("kind".into(), kind.as_str().into());
        }
        serde_json::Value::Object(out)
    }
}

/// Every entry in `entries`, in order, judged.
///
/// Two names are one when their [`fold_label`]s are equal. `names` are the names the aliases
/// stand beside — the label, and for a class its own name
/// — each with the clash it makes. An alias equal to one of them is reported and is not then
/// compared with later entries; the later entry that repeats an earlier alias is the one
/// reported, so the first stays good.
pub fn judge_aliases(entries: Vec<AliasVerdict>, names: &[(String, AliasClash)]) -> Vec<Judged> {
    let beside: Vec<(String, &AliasClash)> = names
        .iter()
        .map(|(n, clash)| (fold_label(n), clash))
        .filter(|(n, _)| !n.is_empty())
        .collect();
    let mut seen: Vec<(String, String)> = vec![];
    let mut out = vec![];
    for v in entries {
        let place = alias_place(&v);
        let alias: Alias = match v.judgement {
            Ok(a) => a,
            Err(fault) => {
                out.push(Judged::Found(place, None, AliasFinding::Entry(fault)));
                continue;
            }
        };
        let folded = fold_label(&alias.name);
        if folded.is_empty() {
            let clash = AliasClash::FoldsToNothing;
            out.push(Judged::Found(
                place,
                Some(alias.name),
                AliasFinding::Clash(clash),
            ));
            continue;
        }
        if let Some((_, clash)) = beside.iter().find(|(n, _)| *n == folded) {
            out.push(Judged::Found(
                place,
                Some(alias.name),
                AliasFinding::Clash((*clash).clone()),
            ));
            continue;
        }
        if let Some((_, first)) = seen.iter().find(|(n, _)| *n == folded) {
            let clash = AliasClash::Repeats(first.clone());
            out.push(Judged::Found(
                place,
                Some(alias.name),
                AliasFinding::Clash(clash),
            ));
            continue;
        }
        seen.push((folded.clone(), place.clone()));
        out.push(Judged::Kept(KeptAlias {
            place,
            name: alias.name,
            folded,
            kind: alias.kind,
        }));
    }
    out
}

/// Every finding over `entries`, in order, each with where it is and, for a readable entry,
/// the name as written. See [`judge_aliases`].
pub fn alias_findings(
    entries: Vec<AliasVerdict>,
    names: &[(String, AliasClash)],
) -> Vec<(String, Option<String>, AliasFinding)> {
    judge_aliases(entries, names)
        .into_iter()
        .filter_map(|j| match j {
            Judged::Found(place, name, finding) => Some((place, name, finding)),
            Judged::Kept(_) => None,
        })
        .collect()
}

/// The entries of `entries` that [`alias_findings`] does not report, in order: the aliases
/// that add a name, and so the only ones another name can collide with.
pub fn kept_aliases(entries: Vec<AliasVerdict>, names: &[(String, AliasClash)]) -> Vec<KeptAlias> {
    judge_aliases(entries, names)
        .into_iter()
        .filter_map(|j| match j {
            Judged::Kept(k) => Some(k),
            Judged::Found(..) => None,
        })
        .collect()
}

impl Node {
    /// The names this node's aliases stand beside: its label, when it has one.
    pub fn alias_beside(&self) -> Vec<(String, AliasClash)> {
        self.inst
            .label
            .iter()
            .map(|l| (l.clone(), AliasClash::EqualsLabel(l.clone())))
            .collect()
    }

    /// This node's aliases that add a name, read against `class`. See [`kept_aliases`].
    pub fn kept_aliases(&self, class: Option<&Class>) -> Vec<KeptAlias> {
        kept_aliases(self.alias_entries(class), &self.alias_beside())
    }
}

impl Class {
    /// The names this class's own aliases stand beside: its label, when it has one, and its
    /// name.
    pub fn alias_beside(&self) -> Vec<(String, AliasClash)> {
        let mut beside = vec![];
        if !self.label.trim().is_empty() {
            beside.push((
                self.label.clone(),
                AliasClash::EqualsLabel(self.label.clone()),
            ));
        }
        beside.push((self.name.clone(), AliasClash::EqualsName(self.name.clone())));
        beside
    }

    /// This class's own aliases that add a name. See [`kept_aliases`].
    pub fn kept_aliases(&self) -> Vec<KeptAlias> {
        kept_aliases(self.own_alias_verdicts(), &self.alias_beside())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── the fold, copied with fold_label from #2081 ──────────────────────────────────────────────

    /// What two people typing one name disagree about is folded.
    #[test]
    fn case_and_prose_punctuation_fold() {
        assert_eq!(
            fold_label("Lima-Locomotive Works, Inc."),
            "lima locomotive works inc"
        );
        assert_eq!(
            fold_label("  lima   locomotive works inc "),
            "lima locomotive works inc"
        );
        assert_eq!(fold_label("O’Brien (elder)"), fold_label("o'brien elder"));
        assert_eq!(fold_label("1990–1995"), fold_label("1990-1995"));
    }

    /// RFC-0076 §2: a full stop or an apostrophe is dropped, so it joins what it sits between.
    /// Any other separator is a space, and a character that is not a separator is kept, so
    /// `AT&T` is neither `ATT` nor `AT T`.
    #[test]
    fn a_full_stop_and_an_apostrophe_join_what_they_sit_between() {
        assert_eq!(fold_label("U.A.W."), "uaw");
        assert_eq!(fold_label("U.A.W. Local 12"), fold_label("UAW local 12"));
        assert_eq!(fold_label("O'Brien"), fold_label("OBrien"));
        assert_eq!(fold_label("O’Brien"), fold_label("obrien"));
        assert_ne!(fold_label("O'Brien"), fold_label("O Brien"));
        assert_eq!(fold_label("the ‘old’ mill"), fold_label("The old mill."));
        assert_ne!(fold_label("AT&T"), fold_label("ATT"));
        assert_ne!(fold_label("AT&T"), fold_label("AT T"));
    }

    /// The two hazards measured in #1911: a crude fold equates a positive effect with a
    /// negative one, and a squared quantity with the quantity.
    #[test]
    fn a_sign_and_a_superscript_are_kept() {
        assert_ne!(fold_label("e = +0.02"), fold_label("e = −0.02"));
        assert_ne!(fold_label("e = -0.02"), fold_label("e = 0.02"));
        assert_ne!(fold_label("e = –0.02"), fold_label("e = 0.02"));
        assert_ne!(fold_label("Spearman ρ²"), fold_label("Spearman ρ"));
        assert_ne!(fold_label("R2"), fold_label("R"));
    }

    /// A separator between two digits is part of the number.
    #[test]
    fn a_decimal_point_and_a_thousands_comma_are_kept() {
        assert_ne!(fold_label("1.5 cfs"), fold_label("15 cfs"));
        assert_ne!(fold_label("1,000"), fold_label("1 000"));
        assert_eq!(fold_label("Rule 4."), fold_label("rule 4"));
    }

    /// An open question's `?` is kept, so it does not pair with the node it asks about.
    #[test]
    fn a_question_does_not_fold_onto_its_subject() {
        assert_ne!(fold_label("? Traversal"), fold_label("Traversal"));
        assert_eq!(fold_label("?  traversal"), fold_label("? Traversal"));
    }

    #[test]
    fn punctuation_alone_folds_to_nothing() {
        assert_eq!(fold_label(" ... "), "");
        assert_eq!(fold_label(""), "");
    }

    // ── alias_properties and findings ────────────────────────────────────────────────────────────

    fn class(yaml: &str) -> Class {
        Class::parse(".yidam/corpus/union.ont.yml", yaml)
    }

    const PROPS: &str = "class: union\nlabel: Union\ndescription: d\nproperties:\n  \
        - {name: ticker, type: string, description: d}\n  \
        - {name: formerly, type: list, items: string, description: d}\n  \
        - {name: founded, type: date, description: d}\n  \
        - {name: codes, type: list, items: number, description: d}\n  \
        - {name: motto, type: string, retrievable: true, description: d}\n";

    #[test]
    fn alias_properties_fault_each_way_the_rfc_names() {
        let c = class(&format!(
            "{PROPS}alias_properties: [ticker, formerly, absent, founded, codes, motto, 3, ticker]\n"
        ));
        let faults: Vec<String> = c
            .alias_property_verdicts()
            .into_iter()
            .filter_map(|v| v.judgement.err().map(|f| f.to_string()))
            .collect();
        assert_eq!(faults.len(), 5, "{faults:?}");
        assert!(faults[0].contains("`absent`, which the class does not declare"));
        assert!(faults[1].contains("`founded`, whose type is `date`"));
        assert!(faults[2].contains("`codes`, whose type is `list of number`"));
        assert!(faults[3].contains("`motto`, which is also `retrievable:`"));
        assert!(faults[4].contains("is a number, not a property name"));
        assert_eq!(c.alias_sources(), vec!["ticker", "formerly"]);
    }

    #[test]
    fn alias_properties_that_is_not_a_list_is_one_fault() {
        let c = class(&format!("{PROPS}alias_properties: ticker\n"));
        let v = c.alias_property_verdicts();
        assert_eq!(v.len(), 1);
        assert_eq!(
            v[0].judgement,
            Err(AliasPropertyFault::NotAList("a string"))
        );
        assert!(c.alias_sources().is_empty());
        assert!(
            c.malformed.is_none(),
            "a wrong alias_properties is not a malformed class"
        );
    }

    #[test]
    fn a_wrongly_shaped_aliases_does_not_make_the_class_malformed() {
        let c = class(&format!("{PROPS}aliases: {{name: x}}\n"));
        assert!(c.malformed.is_none());
        assert_eq!(c.own_alias_verdicts().len(), 1);
    }

    fn entries(yaml: &str) -> Vec<AliasVerdict> {
        let i = crate::parse::parse_instance(yaml);
        alias_verdicts(
            i.extra.get("aliases"),
            i.properties.as_ref(),
            &["ticker".into()],
        )
    }

    #[test]
    fn the_label_and_a_repeat_are_clashes() {
        let found = alias_findings(
            entries("label: UAW\naliases: [U.A.W., United Auto Workers, united  auto-workers]\nproperties: {ticker: UNITED AUTO WORKERS}\n"),
            &[("UAW".into(), AliasClash::EqualsLabel("UAW".into()))],
        );
        let got: Vec<String> = found.iter().map(|(p, _, f)| format!("{p} {f}")).collect();
        assert_eq!(
            got,
            vec![
                "aliases[0] is the label `UAW` once case and punctuation fold",
                "aliases[2] repeats `aliases[1]` once case and punctuation fold",
                "properties.ticker repeats `aliases[1]` once case and punctuation fold",
            ]
        );
    }

    #[test]
    fn the_class_name_stands_beside_the_label() {
        let found = alias_findings(
            entries("aliases: [Labour Union, labour-union]\n"),
            &[
                ("Union".into(), AliasClash::EqualsLabel("Union".into())),
                (
                    "labour_union".into(),
                    AliasClash::EqualsName("labour_union".into()),
                ),
            ],
        );
        assert_eq!(found.len(), 2);
        assert_eq!(
            found[0].2.to_string(),
            "is the class name `labour_union` once case and punctuation fold"
        );
    }

    #[test]
    fn an_unreadable_entry_is_a_finding_with_no_name() {
        let found = alias_findings(entries("aliases: [{name: ''}, {kind: former}]\n"), &[]);
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|(_, name, _)| name.is_none()));
        assert_eq!(found[0].2.to_string(), "has an empty name");
    }

    /// The fold, not a rule of this module's own: `AT&T` is not `ATT`, a sign is kept, and a
    /// name of punctuation alone is a finding here although the SDK reads it as a name.
    #[test]
    fn aliases_compare_by_the_label_fold() {
        let found = alias_findings(
            entries("aliases: [AT&T, ATT, AT T, '+0.02', '-0.02', '...']\n"),
            &[],
        );
        let got: Vec<String> = found.iter().map(|(p, _, f)| format!("{p} {f}")).collect();
        assert_eq!(
            got,
            vec!["aliases[5] is punctuation alone, so it names nothing"]
        );
    }
}
