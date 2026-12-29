//! The claims a node writes as data: which properties a class declares `type: claim`, and the
//! values a node holds in them.

use super::tags::{parse_tag, tag_of};
use super::{ClaimCounts, INFERENCE, OPEN, VERIFIED};

/// The ontology property type that marks a field as carrying an evidence tag.
pub const CLAIM_PROPERTY_TYPE: &str = "claim";

/// Which properties of each class carry an evidence tag.
///
/// Built once from the `.ont.yml` files and passed to the counters, because the answer is a
/// property of the class rather than of the file being read.
#[derive(Debug, Default, Clone)]
pub struct ClaimFields(std::collections::BTreeMap<String, Vec<String>>);

/// The properties one class declares as `type: claim`, in declaration order.
///
/// **The one reading of `type: claim`, and it was four.** `ClaimFields::load` had its own
/// `serde_yaml` struct over the class file; `pack` and `score` each wrote this filter out by
/// hand over an ontology they already held; `cmd/lint/history` parsed a class blob twice, once
/// for its edges and once for this. Four expressions deciding which fields carry an evidence
/// tag is how a corpus and its own history come to disagree about it — and that disagreement
/// surfaces as a question whose age is measured against an ontology that never applied to it
/// (#1116).
///
/// **A record's `claim` field is here too, as a path** (RFC-0050): `effects[].claim_tag` for
/// the `claim_tag` field of the `list` property `effects`. One list rather than two, because
/// every reader of these names already passes them to the counters in this module and nowhere
/// else — and those counters read a path as one claim per entry, scoped to the entry and not
/// to the node. See [`entry_field`].
pub(crate) fn declared_claim_fields(class: &crate::corpus::Class) -> Vec<String> {
    let mut out: Vec<String> = class
        .properties
        .iter()
        .filter(|p| p.r#type == CLAIM_PROPERTY_TYPE)
        .map(|p| p.name.clone())
        .collect();
    out.extend(class.properties.iter().flat_map(|p| {
        // Only a declaration the gate can hold an instance to: under one it reports, the
        // record has no reading, and its fields are no more a standing than a coined type's.
        let readable = p.r#type == crate::corpus::value::LIST_PROPERTY_TYPE
            && crate::corpus::value::list_declaration_problem(p).is_none();
        p.fields
            .iter()
            .filter(move |f| readable && f.r#type == CLAIM_PROPERTY_TYPE)
            .map(move |f| format!("{}{ENTRY_SEPARATOR}{}", p.name, f.name))
    }));
    out
}

/// What joins a `list` property to its record's `claim` field in a claim-field path.
const ENTRY_SEPARATOR: &str = "[].";

/// `(list, field)` when `path` names a record's claim field, `None` for a node's own.
#[must_use]
pub fn entry_field(path: &str) -> Option<(&str, &str)> {
    path.split_once(ENTRY_SEPARATOR)
}

impl ClaimFields {
    /// Read every class definition in a corpus directory.
    ///
    /// Through [`crate::corpus::read_classes`], so this is the corpus model's parse and not a
    /// second one. A caller that already holds an ontology — `lint`, `pack`, `score`, and the
    /// replay, which holds one that is not on disk at all — calls [`Self::from_classes`] and
    /// reads nothing.
    pub fn load(corpus: &std::path::Path) -> Self {
        Self::from_classes(crate::corpus::read_classes(corpus).iter())
    }

    /// The same declaration, from classes already parsed.
    ///
    /// **Keyed by [`crate::corpus::Class::name`], the file stem.** Until #1116 [`Self::load`]
    /// keyed by the file's declared `class:` where it had one while `pack`, `score` and the
    /// lint fixtures keyed by the stem — one corpus, two answers. The stem is the one that
    /// governs, and the argument is on `Class::name` along with the measurement that says no
    /// corpus on hand can tell the difference.
    pub fn from_classes<'a>(classes: impl IntoIterator<Item = &'a crate::corpus::Class>) -> Self {
        Self::from_declarations(
            classes
                .into_iter()
                .map(|c| (c.name.clone(), declared_claim_fields(c))),
        )
    }

    /// The map written out directly, for a caller whose declarations are not
    /// [`crate::corpus::Class`]es.
    ///
    /// Two of them: a test that wants one class and two field names, and
    /// [`crate::cmd::lint::edge_claims`]'s fixtures. Every reader of a real ontology goes
    /// through [`Self::from_classes`], which is what makes the key one thing.
    ///
    /// **The key is the `.ont.yml` stem**, which is the directory an instance must live in
    /// and the name [`crate::cmd::lint::checks::class_of`] resolves a node to. A caller
    /// keying on anything else gets a map the gate cannot look a node up in.
    pub fn from_declarations(
        declarations: impl IntoIterator<Item = (String, Vec<String>)>,
    ) -> Self {
        Self(
            declarations
                .into_iter()
                .filter(|(_, fields)| !fields.is_empty())
                .collect(),
        )
    }

    pub fn for_class(&self, class: &str) -> &[String] {
        self.0.get(class).map(Vec::as_slice).unwrap_or(&[])
    }
}

/// The reserved key holding the graph. Never descended into by a *node's* counters.
///
/// A class may name its claim-typed property `claim_tag`, which is also the key a link writes
/// its standing under — so a walk that reads a declared field "at any depth" reads the edges'
/// tags as the node's, and reports one standing under two subjects. [`edge_claims`] owns what
/// is under here (#857).
pub(super) const LINKS_KEY: &str = "links";

/// The key a node's own properties sit under.
const PROPERTIES_KEY: &str = "properties";

/// One value a declared claim field holds.
pub(super) struct Declared {
    /// The property it came from — the list, for an entry's.
    pub(super) property: String,
    /// The entry it came from, 1-based, or `None` for the node's own standing.
    pub(super) entry: Option<usize>,
    pub(super) value: String,
}

/// Every value held under one of `fields`, where the class declared it: at the top of
/// `properties:` or of the document, or in an entry of the `list` a path names.
///
/// **A top level and never inside a value, and that is the #1382 repair.** This was a walk over the whole
/// document at any depth, on the argument that "a projected corpus may put its typed fields
/// anywhere" and a declared name has no false positive. It had one: civic-infrastructure's
/// `parameters[].claim_tag: open`, an entry's standing, was read as the node's, beside a
/// declared top-level `inference`. Measured before narrowing, 2026-10-29, over the twenty
/// corpora on hand — 5,132 instance nodes — the any-depth walk found 1,921 declared claim
/// values and **every one of them was at the top of `properties:`**, so the reach this gives
/// up was reaching nothing a corpus wrote but the defect. The document's own top level is
/// kept, though no corpus on hand writes a claim there: it is a key beside `class:`, not
/// inside anything, and the fixtures that pin edge grading write one.
///
/// A list of tags is one claim each — a node carrying two is making two statements about
/// itself — and so is a list of entries: each is its own statement.
pub(super) fn declared_values(doc: &yidam_core::yaml::Value, fields: &[String]) -> Vec<Declared> {
    let tags = |v: &yidam_core::yaml::Value| -> Vec<String> {
        match v {
            yidam_core::yaml::Value::String(s) => vec![s.clone()],
            yidam_core::yaml::Value::Sequence(items) => items
                .iter()
                .filter_map(|i| i.as_str().map(str::to_string))
                .collect(),
            _ => Vec::new(),
        }
    };
    // The two levels a node's own fields are written at. `properties:` is a field nobody
    // would declare `type: claim`, so the root never shadows it.
    let levels = [doc.get(PROPERTIES_KEY), Some(doc)];
    let mut out = Vec::new();
    for path in fields {
        match entry_field(path) {
            None => out.extend(
                levels
                    .iter()
                    .flatten()
                    .filter_map(|level| level.get(path.as_str()))
                    .flat_map(tags)
                    .map(|value| Declared {
                        property: path.clone(),
                        entry: None,
                        value,
                    }),
            ),
            Some((list, field)) => {
                let Some(yidam_core::yaml::Value::Sequence(entries)) =
                    doc.get(PROPERTIES_KEY).and_then(|p| p.get(list))
                else {
                    continue;
                };
                for (i, entry) in entries.iter().enumerate() {
                    out.extend(
                        entry
                            .get(field)
                            .into_iter()
                            .flat_map(tags)
                            .map(|value| Declared {
                                property: list.to_string(),
                                entry: Some(i + 1),
                                value,
                            }),
                    );
                }
            }
        }
    }
    out
}

/// The values alone, for the tallies.
pub(super) fn structural_values(
    doc: &yidam_core::yaml::Value,
    fields: &[String],
    out: &mut Vec<String>,
) {
    out.extend(declared_values(doc, fields).into_iter().map(|d| d.value));
}

/// Markers a node declares structurally, in fields its class named.
pub fn count_structural(text: &str, fields: &[String]) -> ClaimCounts {
    let mut counts = ClaimCounts::default();
    if fields.is_empty() {
        return counts;
    }
    let Ok(doc) = yidam_core::yaml::from_str::<yidam_core::yaml::Value>(text) else {
        return counts;
    };
    let mut values = Vec::new();
    structural_values(&doc, fields, &mut values);
    for v in values {
        match tag_of(&v) {
            Some(VERIFIED) => counts.verified += 1,
            Some(INFERENCE) => counts.inference += 1,
            Some(OPEN) => counts.open += 1,
            _ => {}
        }
    }
    counts
}

/// Keys holding a value that spells a standing, in fields the class did **not** declare
/// `type: claim`.
///
/// The inverse of [`count_structural`], over the same document with the same reach, and that is
/// the whole point of it: a pair returned here is a claim this corpus wrote that the counter
/// would begin counting the moment the declaration existed, and counts as nothing until it does.
/// `(key, value)` per occurrence, in document order.
///
/// **One walk, inverted, rather than a second reading.** Writing this as its own traversal is
/// how a finding and a count come to disagree about which fields a declaration reaches — and the
/// reach is not obvious: [`structural_values`] recurses to any depth and skips
/// [`LINKS_KEY`], because a link's standing belongs to an edge and
/// [`crate::cmd::lint::edge_claims`] grades it there.
///
/// **Bare spellings only, and the exclusion is the measurement.** A bracketed `[open]` in an
/// undeclared field is already counted — the prose arm scans the file's bytes and a bracket is
/// what it looks for — so it is visible, wherever it sits. A bare `open` is read by nothing.
/// The exclusion was measured by running this walk with the bracket test inverted over the
/// sixteen committed corpora: **4 values, in 4 class properties of 2 corpora**, and every one
/// of the four is the literal string `[open]` standing in for a value the corpus does not have
/// yet — `precinct.registered_voters`, `precinct.polling_location`, `election.margin`,
/// `election.turnout`. Reporting those would be telling two corpora to declare a turnout figure
/// as a claim. (A seventeenth repository, `watermark-directory`, gitignores its whole `.yidam/`
/// tree and is outside the population; its uncommitted corpus holds 107 more, and 105 of them
/// are one genuinely undeclared claim field — `record.claim_standings` — which is evidence for
/// the check and not against the exclusion, since those are bracketed and therefore counted.)
///
/// **The reach is the counter's, so a declared name is skipped only where it is counted:** at
/// the top of `properties:` or of the document, and in the entries of a `list` whose record declares it. A
/// `claim_tag` anywhere else — in the entries of a list that declares no fields, nested in a
/// mapping — is a standing [`count_structural`] does not read, and so is reported here, with
/// the top-level property that holds it: the third element, `Some("parameters")`. That one's
/// repair is a `list` with a `claim` field rather than a top-level declaration (RFC-0050).
pub fn undeclared_structural_tags(
    text: &str,
    declared: &[String],
) -> Vec<(String, String, Option<String>)> {
    let Ok(mut doc) = yidam_core::yaml::from_str::<yidam_core::yaml::Value>(text) else {
        return Vec::new();
    };
    // Lift out what is counted, then walk what is left: the inverse of the reader by
    // construction rather than by a second statement of where it reads.
    if let Some(root) = doc.as_mapping_mut() {
        for path in declared.iter().filter(|p| entry_field(p).is_none()) {
            root.remove(path.as_str());
        }
    }
    if let Some(properties) = doc
        .get_mut(PROPERTIES_KEY)
        .and_then(yidam_core::yaml::Value::as_mapping_mut)
    {
        for path in declared {
            match entry_field(path) {
                None => {
                    properties.remove(path.as_str());
                }
                Some((list, field)) => {
                    if let Some(yidam_core::yaml::Value::Sequence(entries)) =
                        properties.get_mut(list)
                    {
                        for entry in entries {
                            if let Some(m) = entry.as_mapping_mut() {
                                m.remove(field);
                            }
                        }
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    undeclared_tags_in(&doc, None, false, 0, &mut out);
    out
}

/// `holder` is the top-level property a nested value sits under, once the walk is inside one;
/// `in_properties` is whether `value` is the `properties:` mapping itself.
fn undeclared_tags_in(
    value: &yidam_core::yaml::Value,
    holder: Option<&str>,
    in_properties: bool,
    depth: usize,
    out: &mut Vec<(String, String, Option<String>)>,
) {
    match value {
        yidam_core::yaml::Value::Mapping(map) => {
            for (k, v) in map {
                let key = k.as_str().unwrap_or_default();
                // `links:` and `yidam:` are the two blocks a node carries that are not the
                // corpus speaking: an edge's standing belongs to the edge, and a carried
                // finding's `standing: open` was written by `yidam propose` and is counted
                // as nothing the corpus claims. Telling a corpus to declare `standing` as a
                // claim property because a tool wrote one into its node would be this walk's
                // worst finding.
                if depth == 0 && (key == LINKS_KEY || key == crate::findings::CONTAINER) {
                    continue;
                }
                let scalars: Vec<&str> = match v {
                    yidam_core::yaml::Value::String(s) => vec![s.as_str()],
                    yidam_core::yaml::Value::Sequence(items) => items
                        .iter()
                        .filter_map(yidam_core::yaml::Value::as_str)
                        .collect(),
                    _ => Vec::new(),
                };
                for s in scalars {
                    if !s.trim().starts_with('[') && parse_tag(s).is_some() {
                        out.push((
                            key.to_string(),
                            s.trim().to_string(),
                            holder.map(str::to_string),
                        ));
                    }
                }
                // A key of `properties:` is the holder of everything beneath it.
                let next = if in_properties { Some(key) } else { holder };
                let entering = depth == 0 && key == PROPERTIES_KEY;
                undeclared_tags_in(v, next, entering, depth + 1, out);
            }
        }
        yidam_core::yaml::Value::Sequence(items) => {
            for item in items {
                undeclared_tags_in(item, holder, false, depth + 1, out);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::super::edges::node_standing;
    use super::super::serve::{claims_in_node, ClaimScope};
    use super::super::{count_in_node, count_in_source, has_open_claim, is_question_node};
    use super::*;
    use tempfile::TempDir;

    /// One class, named by its file. The stem is what [`ClaimFields`] keys by, so a fixture
    /// whose `class:` says something else is still filed under `class` (#1116) — which is
    /// why this takes the name rather than letting the YAML supply it.
    fn corpus_named(class: &str, ont: &str) -> (TempDir, std::path::PathBuf) {
        let tmp = TempDir::new().unwrap();
        let corpus = tmp.path().join(".yidam/corpus");
        std::fs::create_dir_all(corpus.join(class)).unwrap();
        std::fs::write(corpus.join(format!("{class}.ont.yml")), ont).unwrap();
        (tmp, corpus)
    }

    fn corpus_with(ont: &str) -> (TempDir, std::path::PathBuf) {
        corpus_named("lead", ont)
    }

    const TYPED: &str = "class: lead\nlabel: Lead\nproperties:\n  \
                         - name: claim_tag\n    type: claim\n    description: The tag.\n";

    /// The reported case, reproduced: a node whose tag is a structured value.
    ///
    /// `open-questions` returned 2 of 26 against a corpus shaped like this, because the
    /// bracketed token never appears in the bytes.
    #[test]
    fn a_structured_tag_is_seen() {
        let (_t, corpus) = corpus_with(TYPED);
        let fields = ClaimFields::load(&corpus);
        assert_eq!(fields.for_class("lead"), ["claim_tag"]);

        let node = "class: lead\nlabel: A lead\nproperties:\n  claim_tag: open\n";
        assert_eq!(count_in_source(node).open, 0, "the text scan sees nothing");
        assert!(has_open_claim("A lead", node, fields.for_class("lead")));
        assert_eq!(count_in_node(node, fields.for_class("lead")).open, 1);
    }

    /// The workaround a consumer adopted to satisfy the old scan must not now count twice.
    ///
    /// `claim_tag: "[open]"` is visible to both passes. A corpus that reshaped its data to be
    /// seen at all should not be penalised for it the moment the fix lands.
    #[test]
    fn a_bracketed_structured_tag_counts_once() {
        let (_t, corpus) = corpus_with(TYPED);
        let fields = ClaimFields::load(&corpus);
        let node = "class: lead\nlabel: A lead\nproperties:\n  claim_tag: \"[open]\"\n";
        assert_eq!(count_in_source(node).open, 1, "the text scan sees it");
        assert_eq!(count_in_node(node, fields.for_class("lead")).open, 1);
    }

    /// Prose and structure both, on one node, are two claims.
    #[test]
    fn prose_and_structure_are_separate_claims() {
        let (_t, corpus) = corpus_with(TYPED);
        let fields = ClaimFields::load(&corpus);
        let node = "class: lead\nlabel: A lead\ndescription: Unresolved. [open]\n\
                    properties:\n  claim_tag: open\n";
        assert_eq!(count_in_node(node, fields.for_class("lead")).open, 2);
    }

    /// The reason the ontology declares *which* field, rather than any bare `open` counting.
    ///
    /// A ballot measure with `status: open` is not an open claim, and a corpus cannot opt out
    /// of a false positive it never asked for.
    ///
    /// The class here declares **both** kinds of property, which is the version that bites: a
    /// first draft of this test used a class declaring nothing, so removing the `type: claim`
    /// filter entirely still passed it. A guarantee about which fields are read cannot be
    /// tested by a corpus with no fields.
    #[test]
    fn a_declared_non_claim_field_holding_the_word_open_is_not_a_claim() {
        let (_t, corpus) = corpus_with(
            "class: lead\nlabel: Lead\nproperties:\n  \
             - name: status\n    type: string\n    description: Procedural state.\n  \
             - name: claim_tag\n    type: claim\n    description: The tag.\n",
        );
        let fields = ClaimFields::load(&corpus);
        assert_eq!(
            fields.for_class("lead"),
            ["claim_tag"],
            "only the claim-typed one"
        );

        let node = "class: lead\nlabel: A measure\nproperties:\n  status: open\n";
        assert!(!has_open_claim("A measure", node, fields.for_class("lead")));
        assert_eq!(count_in_node(node, fields.for_class("lead")).open, 0);
    }

    /// A corpus declaring no claim field at all reads exactly as it did before.
    #[test]
    fn a_class_declaring_no_claim_field_contributes_none() {
        let (_t, corpus) = corpus_with("class: lead\nlabel: Lead\n");
        // Zero declared fields is the common case, and means this reads exactly as it did
        // before — which is what makes the feature additive rather than a migration.
        assert!(ClaimFields::load(&corpus).for_class("lead").is_empty());
    }

    /// A corpus that declares nothing behaves exactly as it did. That is what makes this
    /// additive rather than a migration.
    #[test]
    fn a_prose_corpus_is_unaffected() {
        let node = "class: lead\nlabel: A lead\ndescription: Unresolved. [open]\n";
        assert!(has_open_claim("A lead", node, &[]));
        assert_eq!(count_in_node(node, &[]), count_in_source(node));
        assert!(has_open_claim("? A question", "class: lead\n", &[]));
    }

    /// Both spellings, so nobody reshapes their data a second time.
    #[test]
    fn either_spelling_of_the_value_is_read() {
        let (_t, corpus) = corpus_with(TYPED);
        let f = ClaimFields::load(&corpus);
        for value in ["open", "\"[open]\"", " open "] {
            let node = format!("class: lead\nlabel: L\nproperties:\n  claim_tag: {value}\n");
            assert!(has_open_claim("L", &node, f.for_class("lead")), "{value:?}");
        }
    }

    /// A node making two statements about itself is two claims.
    #[test]
    fn a_list_of_tags_is_one_claim_each() {
        let (_t, corpus) = corpus_with(TYPED);
        let f = ClaimFields::load(&corpus);
        let node = "class: lead\nlabel: L\nproperties:\n  claim_tag:\n    - verified\n    - open\n";
        let counts = count_in_node(node, f.for_class("lead"));
        assert_eq!((counts.verified, counts.open), (1, 1));
    }

    /// #1382: a declared name nested inside a property's value is an entry's standing, not
    /// the node's, and the reader no longer reaches it. It was found "wherever the corpus put
    /// it", and where civic-infrastructure put it was `parameters[].claim_tag: open` beside
    /// a node whose own standing was `inference`. Nothing is counted there now — the
    /// corpus's repair is a `list` with a `claim` field, which `claim-property-undeclared`
    /// names.
    #[test]
    fn a_nested_declared_field_is_not_the_nodes() {
        let (_t, corpus) = corpus_with(TYPED);
        let f = ClaimFields::load(&corpus);
        let node = "class: lead\nlabel: L\nproperties:\n  claim_tag: inference\n  evidence:\n    - claim_tag: open\n";
        assert!(!has_open_claim("L", node, f.for_class("lead")));
        assert_eq!(count_in_node(node, f.for_class("lead")).total(), 1);
        assert_eq!(node_standing(node, f.for_class("lead")), Some("inference"));
        assert_eq!(
            undeclared_structural_tags(node, f.for_class("lead")),
            [(
                "claim_tag".to_string(),
                "open".to_string(),
                Some("evidence".to_string())
            )]
        );
    }

    const RECORDS: &str = "class: lead\nlabel: Lead\nproperties:\n  \
                           - name: claim_tag\n    type: claim\n    description: The tag.\n  \
                           - name: effects\n    type: list\n    description: Effects.\n    \
                           fields:\n      - { name: label, type: string }\n      \
                           - { name: claim_tag, type: claim }\n";

    /// RFC-0050: a record's `claim` field is one claim per entry, served as a statement, and
    /// none of them is the node's standing — an `[open]` entry of a `[verified]` node leaves
    /// the node verified and the entry open, which is the sentence #1391 could not write.
    #[test]
    fn an_entrys_claim_is_counted_once_per_entry_and_is_not_the_nodes() {
        let (_t, corpus) = corpus_with(RECORDS);
        let f = ClaimFields::load(&corpus);
        assert_eq!(f.for_class("lead"), ["claim_tag", "effects[].claim_tag"]);
        let node = "class: lead\nlabel: L\nproperties:\n  claim_tag: verified\n  effects:\n    - { label: short, claim_tag: open }\n    - { label: long, claim_tag: \"[open]\" }\n    - { label: none }\n";
        let fields = f.for_class("lead");
        let counts = count_in_node(node, fields);
        assert_eq!((counts.verified, counts.inference, counts.open), (1, 0, 2));
        assert_eq!(node_standing(node, fields), Some("verified"));
        assert!(
            has_open_claim("L", node, fields),
            "an open entry is an open question"
        );
        let entries: Vec<_> = claims_in_node(node, fields)
            .into_iter()
            .filter(|c| c.scope == ClaimScope::Statement)
            .map(|c| (c.text, c.property))
            .collect();
        assert_eq!(
            entries,
            [
                ("effects item 1".to_string(), Some("effects".to_string())),
                ("effects item 2".to_string(), Some("effects".to_string())),
            ],
            "the bracketed entry is one claim, not also a prose sighting"
        );
        assert!(undeclared_structural_tags(node, fields).is_empty());
    }

    /// A record under a declaration the gate reports has no reading: its `claim` field is not
    /// a path, so it is neither counted nor exempted from the finding.
    #[test]
    fn an_unreadable_list_declares_no_entry_claims() {
        let (_t, corpus) = corpus_with(
            "class: lead\nlabel: Lead\nproperties:\n  - name: effects\n    type: list\n    description: E.\n    items: string\n    fields:\n      - { name: claim_tag, type: claim }\n",
        );
        assert!(ClaimFields::load(&corpus).for_class("lead").is_empty());
    }

    /// The class name comes from the filename when the field is absent, matching every other
    /// reader of an `.ont.yml`.
    #[test]
    fn a_class_is_named_by_its_file_when_it_does_not_say() {
        let (_t, corpus) = corpus_with(
            "label: Lead\nproperties:\n  - name: claim_tag\n    type: claim\n    description: x\n",
        );
        assert_eq!(ClaimFields::load(&corpus).for_class("lead"), ["claim_tag"]);
    }

    /// And when it says something else. Until #1116 this reader keyed by the declared
    /// `class:` where there was one, so a class whose field disagreed with its file was
    /// filed under a name `class_of` can never resolve a node to — the map was there and
    /// every lookup missed it.
    #[test]
    fn a_class_declaring_another_name_is_keyed_by_its_file() {
        let (_t, corpus) = corpus_with(
            "class: measure\nlabel: Lead\nproperties:\n  \
             - name: claim_tag\n    type: claim\n    description: x\n",
        );
        let f = ClaimFields::load(&corpus);
        assert_eq!(f.for_class("lead"), ["claim_tag"]);
        assert!(f.for_class("measure").is_empty());
    }

    /// **The distinction the rename exists for.** A node stuffed with open claims — in prose,
    /// in a declared field, and in a carried finding — is not thereby a question, and the two
    /// predicates must disagree about it. Measured downstream at 60.1% against 0.36%: if this
    /// test ever passes with one predicate standing in for the other, the twenty-fold error
    /// RFC-0037 documents is back.
    ///
    /// The shape is taken from a real node rather than invented. One corpus declares
    /// `attestation_standing` as a `type: claim` property, and its `technique/blast-beat.yml`
    /// reads `open` there — how well the technique is attested is unsettled, and the node is
    /// still a technique. The carried finding is the one arm no corpus exercises: **0 of 2,770
    /// nodes** across sixteen corpora carry one, so this fixture is the only place it is read
    /// alongside the other three.
    #[test]
    fn a_node_full_of_open_claims_is_not_a_question_node() {
        let (_t, corpus) = corpus_named(
            "technique",
            "class: technique\nlabel: Technique\nproperties:\n  \
             - name: attestation_standing\n    type: claim\n    description: How attested.\n",
        );
        let fields = ClaimFields::load(&corpus);
        let node = "class: technique\nlabel: Blast Beat\nproperties:\n  \
                    attestation_standing: open\ndescription: |\n  \
                    Who played it first is [open].\nyidam:\n  findings:\n    \
                    - id: 7f3a1c94b2e1\n      check: orphan-in\n      opened_at: 4f2a1c9\n      \
                    detail: 'nothing links to this node'\n      standing: open\n";

        // All three non-label arms, so a regression in any one of them still leaves the test
        // asserting the distinction rather than silently resting on the survivors.
        assert!(
            count_structural(node, fields.for_class("technique")).open > 0,
            "the declared field is read"
        );
        assert!(
            crate::findings::parse(node)
                .iter()
                .any(|f| f.standing == "open"),
            "the carried finding is read — the arm no real corpus supplies"
        );
        assert!(
            has_open_claim("Blast Beat", node, fields.for_class("technique")),
            "so it carries an open claim"
        );
        assert!(
            !is_question_node("Blast Beat"),
            "and it is still a technique, not a question"
        );
    }
}
