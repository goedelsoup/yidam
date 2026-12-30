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
use std::fmt;
use yidam_core::alias::{alias_verdicts, shape, Alias, AliasFault, AliasKind, AliasVerdict};
use yidam_core::yaml::Value;

use super::fold_label;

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

    /// The entries of the class's own `aliases:` that are `name`, each with its position and
    /// its spelling: what `alias-declaration-invalid` would report were the class called that.
    ///
    /// Judged by [`judge_aliases`], one entry at a time, so an earlier entry of the same name
    /// does not hide a later one.
    pub fn aliases_that_are(&self, name: &str) -> Vec<(usize, String)> {
        let beside = [(name.to_string(), AliasClash::EqualsName(name.to_string()))];
        let entries = self.own_alias_verdicts().into_iter();
        entries
            .filter_map(|v| {
                let at = v.index?;
                match judge_aliases(vec![v], &beside).pop()? {
                    Judged::Found(_, Some(written), AliasFinding::Clash(clash))
                        if clash == beside[0].1 =>
                    {
                        Some((at, written))
                    }
                    _ => None,
                }
            })
            .collect()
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

// ── what a corpus calls a class ──────────────────────────────────────────────────────────────

/// Which of a class's names an asker's word matched (RFC-0100 §3.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NamedBy {
    /// The `<class>.ont.yml` stem, compared exactly.
    Slug,
    /// The class's `label:`, compared by [`fold_label`].
    Label,
    /// One of the class's kept aliases (RFC-0076), compared by [`fold_label`].
    Alias,
}

impl NamedBy {
    /// The phrase a sentence uses for it: "names it by …".
    pub fn phrase(self) -> &'static str {
        match self {
            Self::Slug => "its name",
            Self::Label => "its label",
            Self::Alias => "a declared other name",
        }
    }

    /// The same without an owner: "`note` is … of two classes".
    pub fn noun(self) -> &'static str {
        match self {
            Self::Slug => "the name",
            Self::Label => "the label",
            Self::Alias => "a declared other name",
        }
    }
}

impl Class {
    /// Every name this class goes by, as written: its slug, its label when it has one, and
    /// each alias it keeps.
    ///
    /// **The one list of a class's names.** [`classes_named`] resolves against it and
    /// `covers --across` builds its class words from it, so the hint that says a dependency
    /// names a class and the check that says a dependency names a word read one list.
    pub fn names(&self) -> Vec<(NamedBy, String)> {
        let mut out = vec![(NamedBy::Slug, self.name.clone())];
        if !self.label.trim().is_empty() {
            out.push((NamedBy::Label, self.label.clone()));
        }
        out.extend(
            self.kept_aliases()
                .into_iter()
                .map(|a| (NamedBy::Alias, a.name)),
        );
        out
    }
}

/// The classes one of whose kept aliases folds to `folded`, in declaration order.
///
/// What a class argument that is no class's name is resolved by (RFC-0076 §5). Two owners
/// is a collision `alias-collides` reports, and the caller's to refuse.
pub fn classes_aliased<'a>(classes: &'a [Class], folded: &str) -> Vec<&'a Class> {
    if folded.is_empty() {
        return Vec::new();
    }
    classes
        .iter()
        .filter(|c| c.kept_aliases().iter().any(|a| a.folded == folded))
        .collect()
}

/// The classes of `classes` that `name` names, and by which of their names (RFC-0100 §3.2).
///
/// The slug wins, compared exactly, as it does for every class argument: a class filed as
/// `organization` is `organization` whatever another class calls itself. Only a name that is
/// no class's slug is compared with labels and then with aliases, both by [`fold_label`]. A
/// name two classes share is returned for both, and never guessed between.
pub fn classes_named<'a>(classes: &'a [Class], name: &str) -> Vec<(&'a Class, NamedBy)> {
    if let Some(class) = classes.iter().find(|c| c.name == name) {
        return vec![(class, NamedBy::Slug)];
    }
    let folded = fold_label(name);
    if folded.is_empty() {
        return Vec::new();
    }
    let by_label: Vec<(&Class, NamedBy)> = classes
        .iter()
        .filter(|c| !c.label.trim().is_empty() && fold_label(&c.label) == folded)
        .map(|c| (c, NamedBy::Label))
        .collect();
    if !by_label.is_empty() {
        return by_label;
    }
    classes_aliased(classes, &folded)
        .into_iter()
        .map(|c| (c, NamedBy::Alias))
        .collect()
}

/// What a name means in a corpus that did not write it: [`classes_named`], decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Meant {
    /// No class here goes by it.
    Nothing,
    /// The one class that does, by its slug, and which of its names matched.
    One(String, NamedBy),
    /// Every class that does, by slug, when more than one shares the label or alias.
    Several(Vec<String>, NamedBy),
}

/// The class `name` means among `classes`.
///
/// **What `query --across` runs by and what the `elsewhere` hint offers by** (#3097). One
/// function, so the hint cannot offer a run that then leaves the corpus out.
pub fn class_meant(classes: &[Class], name: &str) -> Meant {
    let named = classes_named(classes, name);
    match named.as_slice() {
        [] => Meant::Nothing,
        [(class, by)] => Meant::One(class.name.clone(), *by),
        [(_, by), ..] => Meant::Several(named.iter().map(|(c, _)| c.name.clone()).collect(), *by),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ── what a corpus calls a class ──────────────────────────────────────────────────────────

    fn named(classes: &[Class], name: &str) -> Vec<(String, NamedBy)> {
        classes_named(classes, name)
            .into_iter()
            .map(|(c, by)| (c.name.clone(), by))
            .collect()
    }

    /// A class is found by its slug, by its label and by an alias, and the slug wins.
    #[test]
    fn a_class_is_named_by_slug_label_or_alias_and_the_slug_wins() {
        let classes = vec![
            Class::parse(
                "corpus/parcel.ont.yml",
                "class: parcel\nlabel: Land Parcel\naliases:\n  - lot\n  - Tax-Lot\n",
            ),
            // Its label is another class's slug, and the slug is what the name means.
            Class::parse("corpus/lot.ont.yml", "class: lot\nlabel: parcel\n"),
        ];
        assert_eq!(
            named(&classes, "parcel"),
            [("parcel".into(), NamedBy::Slug)]
        );
        assert_eq!(named(&classes, "lot"), [("lot".into(), NamedBy::Slug)]);
        assert_eq!(
            named(&classes, "land parcel"),
            [("parcel".into(), NamedBy::Label)]
        );
        assert_eq!(
            named(&classes, "tax lot"),
            [("parcel".into(), NamedBy::Alias)]
        );
        assert!(named(&classes, "building").is_empty());
        assert!(named(&classes, "  ").is_empty());
    }

    /// The list a resolver reads is the list `covers --across` takes its class words from.
    #[test]
    fn a_class_lists_every_name_it_goes_by() {
        let class = Class::parse(
            "corpus/parcel.ont.yml",
            "class: parcel\nlabel: Land Parcel\naliases:\n  - lot\n",
        );
        assert_eq!(
            class.names(),
            [
                (NamedBy::Slug, "parcel".to_string()),
                (NamedBy::Label, "Land Parcel".to_string()),
                (NamedBy::Alias, "lot".to_string()),
            ]
        );
        let bare = Class::parse("corpus/note.ont.yml", "class: note\n");
        assert_eq!(bare.names(), [(NamedBy::Slug, "note".to_string())]);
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
