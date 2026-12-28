//! Properties any class may carry, whatever its own ontology declares.
//!
//! `.yidam/corpus/universal.yml` is the corpus speaking about itself rather than about one
//! of its classes, and it exists because the alternative was measured and rejected. A
//! derived repository carries `seeded_because` — *why this node is in the corpus at all* —
//! on nodes of six different classes. Declaring it per class would have been sixteen copies
//! of one decision, and a seventeenth class would silently not have it.
//!
//! The same file answers the other half. That corpus also carries `fy2024_profile`,
//! `fy2021_idea_part_b`, `fy2027_scale`: a fiscal year's figures pasted onto the node they
//! describe. They recur, so they are not typos, but declaring them by name would mean
//! editing an ontology every July to permit next year's. The year in the name is what makes
//! them self-describing, so a `pattern:` matches them and a `name:` matches the first kind.
//!
//! Between them these were 29 of that corpus's 29 `undeclared-property` findings — every
//! one of which was the corpus working as designed.
//!
//! # The same file says which relationships assert something
//!
//! `edge_claims:` is the other thing a corpus knows about itself and cannot say per class. An
//! edge is a claim written as structure (`guidelines/agent-conduct.md`, *An edge is a claim*),
//! and a corpus that tags its edges has to name the relationships that are **bookkeeping** —
//! `instance-of`, `concerns`, `subject-of` — because a tag on one of those would assert a
//! standing about nothing. Those relationships are authored by many classes at once, so
//! declaring them per class is the same sixteen copies of one decision the property list
//! exists to avoid.
//!
//! The exemption list and the gate are **separate keys**, and that is deliberate. A corpus
//! naming three structural verbs is exempting them; it is not asking to have every other edge
//! in the corpus reported. `required: true` is the ask, written once and on purpose.
//!
//! # The same file says whether to propose refusals
//!
//! `refusals: propose: true` asks `refusal-undeclared` to name every paragraph that reads like a
//! refusal and declares neither `refuses:` nor `not_refusals:` (RFC-0057). It is an ask for the
//! same reason `edge_claims: required:` is one: the proposer's precision is 0.593, so a corpus
//! that never agreed to it would open with thousands of findings it did not request.
//!
//! # Not a way to stop declaring things
//!
//! This is deliberately *not* `property_policy: characteristic`, the property-side twin of
//! [`crate::corpus::EdgePolicy`]. That corpus measured its own property
//! vocabulary at 94% declared and its relationship vocabulary at 68%, and concluded the
//! first was effectively closed and worth gating on. It wants `undeclared-property`; what
//! it lacked was a way to say that two specific shapes are apparatus rather than schema.
//! A blanket opt-out would have thrown away the gate that catches the next real typo.

use std::path::Path;

use regex::Regex;

use crate::corpus::Class;

/// The file's name under the corpus directory.
pub const FILENAME: &str = "universal.yml";

/// The corpus-relative path a finding names this file by.
///
/// Spelled out rather than derived, because a finding is reported about a corpus whose root
/// the check does not hold — [`crate::cmd::lint::checks::malformed_yaml`] is answered about
/// records and about this one file, and the records carry their own `rel`. Held to
/// [`Universal::path`] by [`tests::the_relative_path_is_the_one_the_loader_reads`], so the two
/// spellings cannot drift.
pub const REL: &str = ".yidam/corpus/universal.yml";

/// One universally-permitted property: matched by exact name, or by a pattern.
pub struct UniversalProperty {
    /// The exact property name, when the declaration named one.
    pub name: Option<String>,
    /// A compiled anchor-free regex over the property name, when it declared a pattern.
    /// A declaration whose pattern does not compile is dropped rather than fatal — see
    /// [`Universal::load`].
    pub pattern: Option<Regex>,
    /// The declared type, checked by `property-type` exactly as a class's own would be.
    /// Universal does not mean untyped: `seeded_because` is prose and a fiscal-year
    /// snapshot is prose, and a `claim` written into either is still counted as no claim.
    pub r#type: String,
}

impl UniversalProperty {
    fn matches(&self, key: &str) -> bool {
        self.name.as_deref() == Some(key) || self.pattern.as_ref().is_some_and(|p| p.is_match(key))
    }
}

/// Every universal property this corpus declares. Empty when the file is absent, which is
/// every corpus that has not needed one.
#[derive(Default)]
pub struct Universal {
    properties: Vec<UniversalProperty>,
    /// Top-level keys any class's instances may carry as prose.
    ///
    /// The same argument the property list makes, one axis over: `summary` is apparatus that
    /// applies to every class, and declaring it per class would be sixteen copies of one
    /// decision with a seventeenth class silently missing it. See [`crate::prose`].
    prose: Vec<String>,
    /// What the corpus has said about tagging its edges. See [`EdgeClaims`].
    edge_claims: EdgeClaims,
    /// Whether `refusal-undeclared` proposes refusals over this corpus's prose (RFC-0057).
    ///
    /// **Absent means no.** The proposer is wrong four times in ten, and a corpus that has not
    /// asked for it should not open with one Info finding per negation in a tagged paragraph.
    propose_refusals: bool,
    /// Why the bytes did not parse, when they did not. See [`Universal::parse`].
    ///
    /// Carried for the reason [`crate::corpus::Class::malformed`] is, and it is the same arm:
    /// every field above this one is a `Vec` or a `bool`, so a file nobody could read is
    /// indistinguishable from a corpus that declared nothing universal — and
    /// `undeclared-property`, `property-type`, `edge-untagged` and `node-too-long` are then
    /// each checking an instance against declarations that were on disk the whole time.
    /// [`crate::cmd::lint::checks::malformed_yaml`] reports it.
    malformed: Option<String>,
}

/// What a corpus has said about the standing of its own edges (#587).
///
/// An edge is a claim written as structure, and until this existed the corpus's most
/// load-bearing assertions were the only ones exempt from its own evidence discipline: a
/// `claim_tag` on a link survived the parse and nothing read it.
///
/// **Two keys and not one**, because they answer two different questions. `structural:` says
/// which relationships assert nothing about the world; `required:` says that everything else
/// does and must name its standing. A corpus could want the first and not the second — the
/// exemption is a fact about its vocabulary — and turning a gate on as a side effect of
/// recording that fact is the shape this repository has rejected for `edges:` and for
/// `properties:` both.
#[derive(Default)]
pub struct EdgeClaims {
    /// Whether an edge outside [`Self::structural`] must carry `claim_tag`.
    ///
    /// **Absent means no, and the default cannot be otherwise.** Every corpus written before
    /// the field existed tags none of its edges, so a default of `true` would open with one
    /// finding per empirical edge — 1,270 of them in the repository that filed #587, and the
    /// whole graph in one that has never heard of the practice. That is the gate arriving in
    /// a corpus that never agreed to it, which is what `required:` on a class property and
    /// `edge_policy:` on a class both exist to avoid.
    required: bool,
    /// Relationships that are bookkeeping rather than empirical — exempt from tagging.
    ///
    /// Held as written, compared as written: a relationship is already a token the ontology
    /// declares and the instances spell, and normalizing here would be a second opinion about
    /// what `unlicensed-edge` matches literally.
    structural: Vec<String>,
}

#[derive(Default, serde::Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
struct File {
    #[serde(default)]
    properties: Vec<Declared>,
    #[serde(default)]
    prose: Vec<String>,
    #[serde(default)]
    edge_claims: DeclaredEdgeClaims,
    #[serde(default)]
    refusals: DeclaredRefusals,
}

/// Closed, unlike its neighbours: the block holds one switch, and a misspelt `proposes: true`
/// read as "absent means no" would leave the check silently off in a corpus that asked for it.
/// An unknown key fails the parse, and `malformed-yaml` names the file.
#[derive(Default, serde::Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
struct DeclaredRefusals {
    #[serde(default)]
    propose: bool,
}

#[derive(Default, serde::Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
struct DeclaredEdgeClaims {
    #[serde(default)]
    required: bool,
    #[serde(default)]
    structural: Vec<String>,
}

#[derive(serde::Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
struct Declared {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    pattern: Option<String>,
    #[serde(default)]
    r#type: String,
    #[serde(default)]
    #[allow(dead_code)]
    description: String,
}

impl Universal {
    /// A corpus that declares nothing universal, without touching a disk.
    pub const fn empty() -> Self {
        Self {
            properties: Vec::new(),
            prose: Vec::new(),
            edge_claims: EdgeClaims {
                required: false,
                structural: Vec::new(),
            },
            propose_refusals: false,
            malformed: None,
        }
    }

    pub fn path(root: &Path) -> std::path::PathBuf {
        crate::paths::yidam_corpus_dir(root).join(FILENAME)
    }

    /// Read the declarations. `text` is the file's contents — the caller supplies it so the
    /// editor can lint an unsaved buffer, as it does for every class.
    ///
    /// **A declaration that does not compile is dropped, not fatal.** This runs inside the
    /// gate, and a half-typed pattern must degrade to *this property is not universal* —
    /// which reports the property — rather than taking the whole lint run down and leaving
    /// the corpus unchecked. `yidam schema` publishes the file's shape, so the malformed
    /// pattern is underlined where it is being typed.
    ///
    /// **A file that does not parse at all is degraded the same way and *reported*.** That is
    /// the half #1081 is about: the declarations came back empty, [`Self::is_empty`] said the
    /// corpus had declared nothing universal, and every check reading them found nothing to
    /// check and passed — the class arm of #676 on a different file, with no finding anywhere.
    /// The reason is kept on [`Self::malformed`] and reported by
    /// [`crate::cmd::lint::checks::malformed_yaml`], the way a class's is.
    pub fn parse(text: &str) -> Self {
        let (file, malformed): (File, _) = crate::corpus::parse_or_default(text);
        crate::tiers::warn_keys(crate::tiers::Kind::Universal, text);
        let properties = file
            .properties
            .into_iter()
            .filter_map(|d| {
                let pattern = match d.pattern.as_deref() {
                    None => None,
                    Some(p) => Some(Regex::new(p).ok()?),
                };
                (d.name.is_some() || pattern.is_some()).then_some(UniversalProperty {
                    name: d.name,
                    pattern,
                    r#type: d.r#type,
                })
            })
            .collect();
        Self {
            properties,
            prose: file
                .prose
                .into_iter()
                .map(|k| k.trim().to_string())
                .filter(|k| !k.is_empty())
                .collect(),
            edge_claims: EdgeClaims {
                required: file.edge_claims.required,
                structural: file
                    .edge_claims
                    .structural
                    .into_iter()
                    .map(|r| r.trim().to_string())
                    .filter(|r| !r.is_empty())
                    .collect(),
            },
            propose_refusals: file.refusals.propose,
            malformed,
        }
    }

    /// The declarations as they are, with [`Self::malformed`] under the line that explains it
    /// where the pin at `pin` names a later release (#2749).
    pub(crate) fn explained(mut self, pin: &crate::newer::PinAt) -> Self {
        self.malformed = self.malformed.map(|said| {
            let newer = crate::newer::cause(said.as_str(), pin);
            crate::newer::explain_text(said, newer)
        });
        self
    }

    /// Why the declarations did not parse, when they did not.
    pub fn malformed(&self) -> Option<&str> {
        self.malformed.as_deref()
    }

    /// Whether an edge outside the structural list must declare its standing.
    pub fn edge_claims_required(&self) -> bool {
        self.edge_claims.required
    }

    /// Whether the corpus asked `refusal-undeclared` to propose refusals in its prose.
    pub fn propose_refusals(&self) -> bool {
        self.propose_refusals
    }

    /// Whether this relationship is bookkeeping, and so asserts nothing to tag.
    pub fn is_structural_relationship(&self, relationship: &str) -> bool {
        self.edge_claims
            .structural
            .iter()
            .any(|r| r == relationship)
    }

    /// The structural relationships, as declared — what the schema and the report echo back.
    pub fn structural_relationships(&self) -> &[String] {
        &self.edge_claims.structural
    }

    /// The top-level prose keys every class may carry.
    pub fn prose(&self) -> &[String] {
        &self.prose
    }

    pub fn load(root: &Path) -> Self {
        Self::parse(&std::fs::read_to_string(Self::path(root)).unwrap_or_default())
    }

    /// The type declared for this property name, if any class may carry it.
    pub fn declared_type(&self, key: &str) -> Option<&str> {
        self.properties
            .iter()
            .find(|p| p.matches(key))
            .map(|p| p.r#type.as_str())
    }

    /// The declared type of `key` for `class` — the class's own declaration first, then this
    /// file's — with the precedence stated once (#1186).
    ///
    /// Before this, the rule was written out by hand at four sites: `lint::checks`'s
    /// `property_type`, `lint::quotations`'s `checks`, `query::check`'s `declared_type`, and
    /// `embed`'s `ordered_properties`. All four agreed that a class naming the property wins
    /// over `universal.yml` — a class has said something more specific about its own
    /// instances. #1174 moved the quotation reading into `lint::quotations::Declared`, shared
    /// by `quotations::checks` and the citation count, and that is the caller here now.
    ///
    /// **`class` is `None` for a class this corpus does not define, and `universal.yml`
    /// still applies.** This module's own header is the reason: universal properties are
    /// "any class may carry them, whatever its own ontology declares" — including a class
    /// with no ontology entry at all. `lint::checks::property_type` and
    /// `lint::quotations::Declared::in_node` never call this with `None` — each skips a node of an
    /// undefined class before it ever asks about one property, so that the node is reported
    /// once, by `unknown-class`, and not again by every check that reads a declaration. That
    /// is a decision about *which node gets reported*, not about this precedence rule, and
    /// `embed::ordered_properties` has no such reporting concern to defer to: it indexes a
    /// node's properties for `--where` to filter on, and withholding a `date` or `number`
    /// this corpus *did* declare — because the node's own class happens not to be one of
    /// this corpus's `.ont.yml` files — would make the index quietly incomplete for no
    /// reader's benefit. So `embed` is the one caller that passes `None` through, on purpose.
    pub fn declared_type_for<'a>(&'a self, class: Option<&'a Class>, key: &str) -> Option<&'a str> {
        class
            .and_then(|c| c.properties.iter().find(|p| p.name == key))
            .map(|p| p.r#type.as_str())
            .or_else(|| self.declared_type(key))
    }

    /// Whether any class may carry this property name.
    pub fn covers(&self, key: &str) -> bool {
        self.properties.iter().any(|p| p.matches(key))
    }

    /// The exact-named declarations, for the schema compiler to fold into each class.
    pub fn named(&self) -> impl Iterator<Item = (&str, &str)> {
        self.properties
            .iter()
            .filter_map(|p| Some((p.name.as_deref()?, p.r#type.as_str())))
    }

    /// The pattern declarations, as `(regex source, type)` — JSON Schema's
    /// `patternProperties` is keyed by the pattern itself.
    pub fn patterns(&self) -> impl Iterator<Item = (&str, &str)> {
        self.properties
            .iter()
            .filter_map(|p| Some((p.pattern.as_ref()?.as_str(), p.r#type.as_str())))
    }

    /// Whether the corpus declared nothing universal at all — properties, prose, edges or
    /// refusals.
    ///
    /// Every axis, deliberately. A reader asking whether this file says anything is asking
    /// about the file, and answering from the property list alone would report a corpus that
    /// declares only `prose:` — or only `edge_claims:` — as having declared nothing.
    pub fn is_empty(&self) -> bool {
        self.properties.is_empty()
            && self.prose.is_empty()
            && !self.edge_claims.required
            && self.edge_claims.structural.is_empty()
            && !self.propose_refusals
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OHIO: &str = r#"
properties:
  - name: seeded_because
    type: text
    description: Why this node is in the corpus at all
  - pattern: '^fy\d{4}(_\d{2})?_[a-z0-9_]+$'
    type: text
    description: A fiscal year's figures, pasted onto the node they describe
"#;

    /// The two shapes that motivated the file, verbatim from the corpus that reported them.
    #[test]
    fn both_declaration_shapes_match_what_they_were_written_for() {
        let u = Universal::parse(OHIO);
        for key in [
            "seeded_because",
            "fy2024_profile",
            "fy2021_idea_part_b",
            "fy2027_scale",
        ] {
            assert!(u.covers(key), "{key} should be universal");
            assert_eq!(u.declared_type(key), Some("text"));
        }
    }

    /// A pattern is a licence for a *shape*, not for anything that starts the same way.
    /// `fy` alone is not a fiscal-year stamp, and a property misspelt into near-miss is
    /// exactly what `undeclared-property` is for.
    #[test]
    fn a_pattern_does_not_license_a_near_miss() {
        let u = Universal::parse(OHIO);
        for key in ["fyi_note", "fy24_profile", "seeded", "seeded_because_x"] {
            assert!(!u.covers(key), "{key} must still be reported");
        }
    }

    /// Absent is the common case and must read as *nothing is universal* rather than as an
    /// error — a corpus that never needed the file is not misconfigured.
    #[test]
    fn an_absent_or_empty_file_licenses_nothing() {
        for text in ["", "properties: []", "{}"] {
            let u = Universal::parse(text);
            assert!(u.is_empty());
            assert!(!u.covers("anything"));
        }
    }

    /// A pattern still being typed must not take the gate down with it. The property is
    /// reported — which is the safe direction — and the rest of the file still stands.
    #[test]
    fn a_pattern_that_does_not_compile_is_dropped_not_fatal() {
        let u = Universal::parse(
            "properties:\n  - pattern: '[unclosed'\n    type: text\n  - name: seeded_because\n    type: text\n",
        );
        assert!(!u.covers("anything"));
        assert!(
            u.covers("seeded_because"),
            "the rest of the file still stands"
        );
    }

    /// A declaration naming neither is not a declaration, and must not match every property
    /// by matching nothing.
    #[test]
    fn a_declaration_naming_neither_licenses_nothing() {
        let u = Universal::parse("properties:\n  - type: text\n    description: nothing\n");
        assert!(u.is_empty());
    }

    // ── edge claims (#587) ────────────────────────────────────────────────────

    const TAGGED_EDGES: &str = "edge_claims:\n  required: true\n  structural:\n    - instance-of\n    - concerns\n    - subject-of\n";

    #[test]
    fn the_declared_structural_relationships_are_exempt_and_nothing_else_is() {
        let u = Universal::parse(TAGGED_EDGES);
        assert!(u.edge_claims_required());
        for rel in ["instance-of", "concerns", "subject-of"] {
            assert!(u.is_structural_relationship(rel), "{rel} is declared");
        }
        for rel in ["located-in", "within", "flows-into", "instance", "concern"] {
            assert!(!u.is_structural_relationship(rel), "{rel} is not declared");
        }
        assert_eq!(u.structural_relationships().len(), 3);
    }

    /// The exemption list is a fact about the vocabulary; the gate is a separate ask. A
    /// corpus recording the first must not find the second switched on.
    #[test]
    fn naming_structural_relationships_does_not_turn_the_gate_on() {
        let u = Universal::parse("edge_claims:\n  structural:\n    - instance-of\n");
        assert!(!u.edge_claims_required());
        assert!(u.is_structural_relationship("instance-of"));
        assert!(!u.is_empty(), "the file said something");
    }

    /// And the gate without a list is legal: a corpus whose every relationship is empirical
    /// has nothing to exempt.
    #[test]
    fn the_gate_stands_alone_when_there_is_nothing_to_exempt() {
        let u = Universal::parse("edge_claims:\n  required: true\n");
        assert!(u.edge_claims_required());
        assert!(u.structural_relationships().is_empty());
    }

    /// RFC-0057: proposing refusals is asked for, and absent is no.
    #[test]
    fn refusals_are_proposed_only_where_asked() {
        assert!(!Universal::parse("").propose_refusals());
        assert!(!Universal::parse("refusals: {}\n").propose_refusals());
        let u = Universal::parse("refusals:\n  propose: true\n");
        assert!(u.propose_refusals());
        assert!(!u.is_empty(), "the file said something");
    }

    /// A misspelt switch is a malformed file, not a corpus that said no.
    #[test]
    fn a_misspelt_refusals_key_is_reported_not_ignored() {
        let u = Universal::parse("refusals:\n  proposes: true\n");
        assert!(!u.propose_refusals());
        assert!(u.malformed().is_some(), "the typo must be named");
    }

    // ── the parse outcome (#1081) ─────────────────────────────────────────────

    /// The defect: read leniently, a file nobody could read declared nothing, and
    /// `undeclared-property` then reported every property this file permits.
    #[test]
    fn declarations_that_do_not_parse_say_so() {
        // The same unclosed quote that cost a corpus a catalog entry's TTL in #1056.
        let u = Universal::parse("properties:\n  - name: \"seeded_because\n    type: text\n");
        let why = u.malformed().expect("an unclosed quote");
        assert!(!why.is_empty());
        assert!(
            !u.covers("seeded_because"),
            "the declarations are still degraded to empty — the checks downstream are \
             written against a declaration list and guessing at a half-read one is worse"
        );
    }

    /// And a file that parses is not reported, including the two states that look like a
    /// failure and are not: the absent file, and one declaring nothing.
    #[test]
    fn a_file_that_parses_is_not_reported() {
        for text in ["", "properties: []\n", OHIO, TAGGED_EDGES] {
            assert_eq!(Universal::parse(text).malformed(), None, "{text:?}");
        }
        assert_eq!(Universal::empty().malformed(), None);
    }

    /// [`REL`] is what a finding names the file by and [`Universal::path`] is what reads it.
    /// Two spellings of one location, held to each other here.
    #[test]
    fn the_relative_path_is_the_one_the_loader_reads() {
        let root = Path::new("/somewhere/repo");
        assert_eq!(
            Universal::path(root)
                .strip_prefix(root)
                .expect("under the root"),
            Path::new(REL)
        );
    }

    // ── declared_type_for (#1186) ─────────────────────────────────────────────

    /// A class declaring the property wins, whatever `universal.yml` says about the same
    /// name — the class has said something more specific about its own instances.
    #[test]
    fn a_class_declaring_the_key_wins_over_universal() {
        let u = Universal::parse(OHIO);
        let class = Class::parse(
            ".yidam/corpus/gage.ont.yml",
            "properties:\n  - name: seeded_because\n    type: claim\n",
        );
        assert_eq!(
            u.declared_type_for(Some(&class), "seeded_because"),
            Some("claim"),
            "the class's own `claim` beats universal's `text`"
        );
    }

    /// A property the class does not name falls through to `universal.yml`.
    #[test]
    fn a_key_only_universal_declares_falls_through_to_it() {
        let u = Universal::parse(OHIO);
        let class = Class::parse(".yidam/corpus/gage.ont.yml", "properties: []\n");
        assert_eq!(
            u.declared_type_for(Some(&class), "seeded_because"),
            Some("text")
        );
    }

    /// A key neither declares is undeclared, whether or not a class was asked.
    #[test]
    fn a_key_neither_declares_is_undeclared() {
        let u = Universal::parse(OHIO);
        let class = Class::parse(".yidam/corpus/gage.ont.yml", "properties: []\n");
        assert_eq!(
            u.declared_type_for(Some(&class), "nothing_names_this"),
            None
        );
        assert_eq!(u.declared_type_for(None, "nothing_names_this"), None);
    }

    /// `None` is a class this corpus does not define, and `universal.yml`'s declarations
    /// still apply — the decision #1186 asks for, and the one place `embed::ordered_properties`
    /// exercises it: an undefined class is `unknown-class`'s finding, not a reason to drop a
    /// property whose type this corpus otherwise declared.
    #[test]
    fn an_undefined_class_still_gets_universals_declarations() {
        let u = Universal::parse(OHIO);
        assert_eq!(u.declared_type_for(None, "seeded_because"), Some("text"));
    }
}

/// This file's keys, for the public roster: see `src/file_keys.rs`.
#[cfg(test)]
pub(crate) mod keys {
    use super::{Declared, DeclaredEdgeClaims, Universal};
    use crate::file_keys::{names_of, File};
    use crate::prose::{universal_prose, UniversalProse};
    use crate::tiers::Kind as Key;

    const FULL: &str = r#"
properties:
  - name: seeded_because
    pattern: ^x_
    type: text
    description: Why.
prose: [summary]
edge_claims:
  required: true
  structural: [instance-of]
refusals:
  propose: true
"#;

    pub(crate) fn file() -> File {
        File::yaml::<super::File>(Key::Universal, ".yidam/corpus/universal.yml", FULL)
            .unlisted("", &names_of::<super::File>())
            .unlisted("properties[]", &names_of::<Declared>())
            .unlisted("edge_claims", &names_of::<DeclaredEdgeClaims>())
            .reader("Universal::parse", |text| drop(Universal::parse(text)))
            .second_type(names_of::<UniversalProse>())
            .reader("universal_prose", |text| drop(universal_prose(text)))
    }
}
