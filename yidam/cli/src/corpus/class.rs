//! The ontology: `<class>.ont.yml` parsed once, and the derivations over `direction:`.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;

/// Whether a class's `edges:` list bounds what may be said about it, or merely describes it.
///
/// The distinction the ontology could not previously make, and the reason `unlicensed-edge`
/// reported 210 errors against a corpus that was doing nothing wrong. A non-empty `edges:`
/// says *these relationships exist*; on its own it does not say *and no others may*. Reading
/// it as the second is the same over-reading [`source_classes`] refuses when it
/// declines to treat an empty `edges:` as a contract — one field further in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EdgePolicy {
    /// `edges:` names what the class is *defined by*. A relationship outside it is a
    /// deliberate coinage, and not reported: the corpus was asked the question and answered
    /// it. In the corpus that prompted this, 107 distinct undeclared relationships carried
    /// 210 edges and `bears-on` alone carried 16 — a vocabulary, not a typo pile.
    Characteristic,
    /// The vocabulary is closed. Anything outside `edges:` is an error, because the class
    /// said it would be.
    Exhaustive,
    /// The class has not said, which is every class written before the field existed.
    ///
    /// Reported, and does not gate. The typo case is real and worth seeing; gating on it
    /// would enforce a contract nobody wrote. Measured in both directions before choosing:
    /// of the three derived corpora, the two that declare no policy trip this check zero
    /// times either way, and the one that declares `characteristic` on all 18 of its
    /// classes drops from 210 errors to nothing.
    #[default]
    Unstated,
}

impl EdgePolicy {
    /// Parse the declared value. An unrecognized one is [`EdgePolicy::Unstated`] rather
    /// than an error, for the reason [`crate::corpus::value::property_type_violation`] leaves
    /// an unknown type alone: a check that failed on vocabulary it had not heard of would make
    /// coining any impossible. `yidam schema` publishes the enum, so a typo is underlined in the editor
    /// where it can be fixed as it is typed.
    fn parse(raw: Option<&str>) -> Self {
        match raw.map(str::trim) {
            Some("characteristic") => Self::Characteristic,
            Some("exhaustive") => Self::Exhaustive,
            _ => Self::Unstated,
        }
    }
}
/// A class definition parsed once — `<class>.ont.yml`.
pub struct Class {
    pub rel: String,
    /// The file's bytes, as they were read.
    ///
    /// Kept for the reason [`crate::corpus::Node::text`] is kept, and against the same defect: `load_classes`
    /// already had this string in hand and threw it away, so a check over a class's *prose*
    /// had nothing to read but the fields serde happened to keep.
    ///
    /// **The bytes rather than the fields, because the fields are not all of the prose.**
    /// A class writes prose in four places, and measured across 17 corpora the 21 evidence-tag
    /// sites in class files fall in all four: 9 in `description`, 6 in `properties[].description`,
    /// 2 in `edges[].description`, and 4 in `analytic_note`. [`ClassProperty`] and [`ClassEdge`]
    /// declare no `description` field at all — serde parses two of those four straight out of
    /// existence — and `analytic_note` is not on [`ClassFields`] either. A scan over the text
    /// reaches all four at once, and cannot fall behind the next prose field somebody adds.
    pub text: String,
    /// The `description` field: the text that says what kind of thing an instance is.
    /// Deliberately the only field [`crate::cmd::lint::checks::class_asserts_purpose`] reads; see there.
    pub description: String,
    /// The short human name the class gives itself — `Person`, as written.
    ///
    /// Serialised by `graph` and read by nothing else. It is on the model because it was
    /// the field `cmd/graph.rs` could not get from here, and so the reason that module kept
    /// a second parse of every class file (#1116).
    pub label: String,
    /// The class name — `person` for `person.ont.yml`.
    ///
    /// **The file stem, and never the `class:` field inside.** The stem is what governs: an
    /// instance lives in `corpus/<stem>/`, [`crate::cmd::lint::checks::class_of`] resolves a
    /// node's class by reading that directory, and [`super::Corpus::defined_classes`] is the
    /// stem for the same reason. A class file that declares a different `class:` has not
    /// renamed itself; it has written a field nothing resolves by.
    ///
    /// **Four readers used to prefer the declared field, and this is where they stopped.**
    /// `claims`, `prose`, `retrievable` and `cmd/graph.rs` each parsed the class file
    /// themselves and keyed on `class:` where it was present, while `pack`, `score` and the
    /// lint checks keyed on the stem — one corpus, two answers to what a class is called,
    /// and no check reporting the gap. #1116 routed all four through this field.
    ///
    /// **The change is inert on every corpus measured.** 18 corpora, 204 class files, 0 that
    /// declare a `class:` differing from their stem and 0 that omit the field — so no lookup
    /// that resolved before resolves differently. The population is one corpus per
    /// independent checkout on hand: no vendored `.vendor/` or `tonpa/` copy, no
    /// `.claude/worktrees/` or second branch of a repository already counted, and not this
    /// repository's own `examples/` or test fixtures. `yidam schema` requires `class:` on a
    /// class file, which is why the field is always there: a conformant file states the name
    /// its stem already is. **Nothing reports the disagreement**, so a corpus that starts
    /// writing one would be silently re-keyed rather than told; the decision on #1116 was to
    /// document the rule rather than add a check nobody had a case for.
    pub name: String,
    /// The typed fields the class declares, in declaration order.
    pub properties: Vec<ClassProperty>,
    /// The relationships the class licenses, from whichever end authors them.
    pub edges: Vec<ClassEdge>,
    /// Whether [`Self::edges`] is a bound or a description. See [`EdgePolicy`].
    pub edge_policy: EdgePolicy,
    /// Whether an instance must link out — RFC-0064 §6. `outgoing: optional` exempts the
    /// class from `orphan-out`: a root class, a glossary entry, a terminal source nothing
    /// further is said about. Any other value, or none, is `required`, which is what every
    /// class written before the field meant; `yidam schema` publishes the enum so a typo is
    /// underlined rather than read as an exemption. Per class and never per node, so the
    /// exemption is reviewed where the ontology is.
    pub outgoing_optional: bool,
    /// The longest an instance's `description` may be, in lines. `None` when the class has
    /// not said, which is every class written before the field existed — and no check runs.
    ///
    /// **Lines of prose, not lines of file.** `node-too-long` counted the bytes as read until
    /// #588 showed what that charges for: frontmatter, properties, and a `claim_tag` and
    /// `source` on every link, so a node documenting where its edges come from paid for the
    /// provenance out of a budget written to stop descriptions sprawling. A corpus that
    /// raised this number to absorb structural lines can lower it again.
    ///
    /// **There is no default, and that is a measurement rather than a shrug.** The bootstrap
    /// rubric's S7 fixes 40 lines, and across 410 nodes in five real corpora **335 of them
    /// exceed it** — 86%, 86% and 97% in the three mature ones. The same corpora at their
    /// genesis commits run to a median of 35, where 40 is right for three of the four. So 40
    /// is a genesis norm that a corpus grows out of, the growth is what a corpus doing its
    /// job looks like, and there is no knee in the distribution to put a steady-state number
    /// at: it runs smoothly from 20 to 534.
    ///
    /// A class knows what its instances are. One holding statutory obligations quoting the
    /// text they arise from is not the same length as one holding a person, and the corpus
    /// is where that is known. Declaring the number is how it becomes checkable; declining
    /// to declare it leaves the corpus exactly as checked as it was.
    pub max_lines: Option<usize>,
    /// Top-level keys this class's instances carry as prose, beyond `description`.
    ///
    /// Empty is every class written before the field existed, and reads as *this class said
    /// nothing about prose* rather than as *this class has none* — `description` is prose
    /// whatever anything declares. See [`crate::prose`].
    pub prose: Vec<String>,
    /// The two properties that bound an instance in time, and optionally the relationship
    /// over which no two instances may overlap. `None` when the class has not said, which is
    /// every class written before the field existed — and no check runs. See [`Interval`].
    pub interval: Option<Interval>,
    /// The type in `crates/` that implements this class — `Intervention`, as written.
    ///
    /// **`None` is the overwhelming default and no check runs, because the ontology is not
    /// a specification of the code.** Measured over twelve derived corpora: 129 of their
    /// 157 declared classes have no `struct` or `enum` bearing their name, and widening the
    /// match to traits, aliases and every language in the tree makes it *worse* — 165 of
    /// 186, 88%. Five of those corpora match nothing at all. The reason is not that they
    /// are behind: their ontologies model a research domain and their `crates/` model the
    /// pipeline that gathers evidence about it, and there is no expectation that the two
    /// share a name. An unconditional check would call 88% of every ontology debt, which is
    /// exactly the permanently non-empty report [`crate::cmd::check_diff`] was
    /// diff-scoped to avoid.
    ///
    /// So the class says it, or nothing is said — the shape [`Self::max_lines`] and
    /// [`ClassProperty::required`] already have. A class that writes this has made a
    /// statement about the tree, and a tree that contradicts it is the ontology being
    /// contradicted rather than an omission, which is why [`crate::cmd::lint::checks::unimplemented_class`] gates
    /// where `missing-property` does not.
    pub implemented_by: Option<String>,
    /// The declared foundational alignment, or `None` when the corpus chose none — which is
    /// every corpus this repository ships, and a legitimate answer the bootstrap dialogue
    /// offers by name.
    pub foundational_type: Option<FoundationalType>,
    /// Dead alignment spellings this class file carries, as written. Empty for almost every
    /// class; [`crate::cmd::lint::checks::foundational_field_misspelled`] is the only reader.
    pub dead_alignment_fields: Vec<&'static str>,
    /// The `metrics:` entries, each as written (RFC-0071). Empty when the key is absent or is
    /// not a list, which is what the SDKs read it as.
    ///
    /// **Loose values, not typed entries**, so one malformed entry costs only itself: a typed
    /// list would make the whole class malformed and switch off every check that reads it.
    /// [`Class::metric_verdicts`] judges each entry, and `metric-declaration-invalid` reports
    /// the ones that fail.
    pub metrics: Vec<yidam_core::yaml::Value>,
    /// The class's own `aliases:`, as written (RFC-0076): the other names the class itself
    /// goes by. `None` when the key is absent.
    ///
    /// **A loose value**, for [`Self::metrics`]' reason: a wrongly shaped list is one finding
    /// of `alias-declaration-invalid`, not a malformed class. [`Class::own_alias_verdicts`]
    /// reads it.
    pub aliases: Option<yidam_core::yaml::Value>,
    /// The `alias_properties:` declaration, as written (RFC-0076): the properties whose values
    /// are further names of each instance. `None` when the key is absent. Loose for the same
    /// reason; [`Class::alias_property_verdicts`] judges it and [`Class::alias_sources`] is the
    /// part every reader of an instance's aliases uses.
    pub alias_properties: Option<yidam_core::yaml::Value>,
    /// Why the bytes did not parse, when they did not. See [`super::parse_or_default`].
    ///
    /// **The arm this field exists for.** An unreadable instance produces findings that
    /// contradict the file it names; an unreadable *class* produces no findings at all,
    /// because every check that reads a declaration reads an empty list and has nothing to
    /// say. Nothing else on this struct can tell a class that declares no properties from a
    /// class nobody could read, and the two are opposite: the first is an ontology that has
    /// not been filled in, the second is a gate that has been switched off.
    pub malformed: Option<String>,
    /// Each `edges:` entry whose `target` is written and is not a string, as its
    /// relationship and the target: what `edge-target-not-a-string` reports.
    ///
    /// Kept from the one parse of the file (#2743), because [`ClassEdge::target`] cannot say it:
    /// `42` and `"42"` both reach it as text. The check used to parse every class file again
    /// to ask. `None` where the file was not read that way, and there the check reads
    /// [`Self::text`], as it did.
    pub targets_not_strings: Option<Vec<(String, yidam_core::yaml::Value)>>,
}
/// One typed field a class declares.
#[derive(Debug, Default, serde::Deserialize)]
pub struct ClassProperty {
    #[serde(default)]
    pub name: String,
    /// `string`, `text`, `date`, `number`, `ref`, `claim`, `quotation`, `list` — or anything
    /// else, which is unchecked.
    #[serde(default)]
    pub r#type: String,
    /// The scalar type every item of a `list` has, or empty (RFC-0050).
    ///
    /// One of [`yidam_core::ontology::LIST_ITEM_TYPES`]. The list's [`Self::values`] apply to
    /// each item, as they would to one scalar. Carried and ignored off `list`, as `values:`
    /// is off `string`.
    #[serde(default)]
    pub items: String,
    /// The fields of the record every item of a `list` is, or empty (RFC-0050).
    ///
    /// Declared in this grammar, and closed the way the class's own properties are: once a
    /// field is named, an item key no field names is a `property-type` finding, as an
    /// instance key no property names is an `undeclared-property` one. A `claim` field is the
    /// standing of the entry and not of the node, which is what [`crate::claims`] reads it as.
    #[serde(default)]
    pub fields: Vec<ClassProperty>,
    /// What the property is for, as the class writes it.
    ///
    /// Required by `yidam schema`'s class shape, and prose: [`Class::text`] explains why the
    /// *scan* for evidence tags reads the bytes instead, and this field is the structural
    /// half — `graph` serialises it per property so an editor can show it. It is declared
    /// here rather than parsed a second time in `cmd/graph.rs`, which is #1116.
    #[serde(default)]
    pub description: String,
    /// Whether every instance of the class must carry this property (#301).
    ///
    /// **Absent means false.** Every corpus predating this field was written under a schema
    /// where the question could not be asked, so defaulting to `true` would gate every class
    /// in every derived repository on a declaration nobody made — a gate arriving in a
    /// corpus that never agreed to it, which is #257 from the other direction.
    ///
    /// **Kept as written, because `false` and absent are different answers** (#1078). Both
    /// mean an instance may omit the property, so every check that asks *what gates* reads
    /// [`Self::required`] and not this. What differs is whether the ontology was ever asked:
    /// a class that writes `required: false` has decided, and one that writes nothing may
    /// predate the field. Two readers need the difference. `doctor`'s `contract` line asks
    /// whether the ontology answered at all, and `missing-property` reports an omission only
    /// where nobody did (#1055).
    #[serde(default, rename = "required")]
    pub declared_required: Option<bool>,
    /// Whether this property's value is prose (#746).
    ///
    /// **A fifth of what a corpus writes is here and nothing that reads prose could see it.**
    /// Measured over sixteen corpora and 2,763 nodes: 1,895 of them — 68.6% — carry a block
    /// scalar nested inside another key, 14.5% of all node bytes, and 83% of that sits under
    /// `properties`. `properties.method` alone is a block scalar on 341 nodes across 214 KB.
    /// [`crate::claims`] scans the file's bytes and has always counted claims in there; every
    /// check that reads *prose* read the top level only, so `node-too-long` measured a fifth
    /// less than the node, `missing-description` answered *no prose* about a node whose whole
    /// substance is a `properties.verbatim` transcription, and `embed` put none of it in an
    /// embedding.
    ///
    /// **Absent means false**, for [`Self::required`]'s reason exactly. It is also why this is
    /// a flag beside `type` rather than a type of its own: prose-ness is orthogonal to what a
    /// value *is* — `method` and `identifier` are both strings — and a `type: prose` would
    /// change what `compile_class_schema` emits, which is a parity function in three SDKs.
    #[serde(default)]
    pub prose: bool,
    /// The closed set a `string` may hold, or empty for an unbounded one (RFC-0044).
    ///
    /// **Empty means unbounded, and a declared set is closed.** Before this field a class
    /// wrote its set into the description — `plant | refinery | canal` — where nothing reads
    /// it: measured across seven corpora, 40 properties did so and 33 instances already held a
    /// value outside the set their own class documented, and no check reported one. Declaring
    /// the set is what makes it checkable, and there is no open marker because an open list
    /// is the description again. Honoured on `string` only, as `unit` is on `number` only:
    /// `text` is prose, `ref` is a path, `claim` has its own set, and a coined type has said
    /// the gate does not know its shape. [`crate::cmd::lint::checks::property_type`] is the
    /// reader, and [`crate::cmd::migrate`] consults it before a retype into `string`.
    #[serde(default)]
    pub values: Vec<String>,
    /// Whether this property's value belongs in the node's embedding though it is not prose.
    ///
    /// `embed` is the only reader — see [`crate::retrievable`], which held the only parse of
    /// this field until #1116 and now reads it from here.
    ///
    /// **Absent means false**, for [`Self::required`]'s reason.
    #[serde(default)]
    pub retrievable: bool,
    /// The unit a `number` is in, as written, or empty (RFC-0040).
    ///
    /// Read so a metric can inherit it (RFC-0071 §1), and `metric-sums-a-ratio` is the
    /// reader. A value that is not a string reads as empty rather than failing the class, as
    /// the SDKs read it: a wrongly shaped unit is one field's fault, not the file's.
    #[serde(default, deserialize_with = "lenient_string")]
    pub unit: String,
}

/// A string field read as empty when the value is anything else.
///
/// For a key the class reader added after a corpus could already have written it in another
/// shape. A strictly typed field there would turn one odd value into a malformed class, which
/// switches off every check that reads the declaration.
fn lenient_string<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    use serde::Deserialize;
    Ok(match yidam_core::yaml::Value::deserialize(d)? {
        yidam_core::yaml::Value::String(s) => s,
        _ => String::new(),
    })
}
impl ClassProperty {
    /// Whether every instance of the class must carry this property. Absent means false —
    /// see [`Self::declared_required`].
    pub fn required(&self) -> bool {
        self.declared_required.unwrap_or(false)
    }

    /// What `missing-property` does when an instance omits this property.
    ///
    /// The one place the three answers of [`Self::declared_required`] become a verdict. The
    /// check and the `graph` report both read it, so a client labelling a property's omission
    /// and the gate judging one cannot disagree (#1155).
    pub fn omission(&self) -> Omission {
        match self.declared_required {
            Some(true) => Omission::Gates,
            Some(false) => Omission::Licensed,
            None => Omission::Reported,
        }
    }
}

/// What omitting a declared property costs an instance, as `missing-property` decides it.
///
/// A verdict rather than the declaration, because the report's `required` bool folds
/// `required: false` into silence and a client re-deriving the check's rule from it gets
/// the licensed case wrong (#1155).
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Omission {
    /// `required: true`. The omission is an error and fails the gate.
    Gates,
    /// No `required:` at all. The omission is a warning; nobody decided.
    Reported,
    /// `required: false`. The class said an instance may omit it, so nothing is reported.
    Licensed,
}
/// A class's declared valid time: which property is an instance's start, which is its end,
/// and optionally the relationship over which two instances may not both hold at once (#1201).
///
/// **The names are declared, not compiled in.** Across six corpora the pair is spelled at
/// least five ways — `began`/`ended`, `start_date`/`end_date`, `effective_from`/`effective_to`,
/// `not_before`/`not_after`, `born`/`died` — and a fixed pair would fit one of them.
///
/// **Absent is unchecked**, the shape [`Class::max_lines`] has. A `tenure` class exists so a
/// corpus can answer *who held this office in 1893*, and two tenures of one office overlapping
/// give that question two answers; declaring the interval and `exclusive_over` is how the class
/// says so, and [`crate::cmd::lint::checks::interval_overlap`] is the reader.
///
/// `start` and `end` are required and no other key is accepted, so a half-written or
/// misspelled declaration is a class `malformed-yaml` reports rather than one that silently
/// checks nothing: `exclusive: of-office` in place of `exclusive_over:` would otherwise read as
/// a class that declared no exclusivity at all.
#[derive(Debug, Clone, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interval {
    /// The `date` property an instance starts at, inclusive.
    pub start: String,
    /// The `date` property an instance ends at, exclusive. An instance that omits it is open —
    /// still holding — which is what an absent `ended` means on every tenure measured.
    pub end: String,
    /// The relationship no two instances of this class may share a target over while both are
    /// open: `of-office` on a tenure says no two tenures of one office overlap. Read from the
    /// instance's own `links:`; `None` checks the interval's order and nothing else.
    #[serde(default)]
    pub exclusive_over: Option<String>,
    /// The property on the `exclusive_over` target saying how many instances may hold it at
    /// once: `seats` on an office, so a three-member board's staggered terms are not
    /// overlaps. A target that omits it holds one (#1205). `None` is one for every target.
    #[serde(default)]
    pub capacity: Option<String>,
    /// The property on the `exclusive_over` target saying its line of holders is finished:
    /// `line_complete: true` on an office asks `interval-gap` to report a span inside the line
    /// that fewer hold than it seats (#1213). A target that omits it, and `None`, are unchecked.
    #[serde(default)]
    pub complete: Option<String>,
}

/// One relationship a class declares.
#[derive(Debug, Default, serde::Deserialize)]
pub struct ClassEdge {
    #[serde(default)]
    pub relationship: String,
    /// The class at the *other* end, whichever end authors the link.
    ///
    /// Empty when the key is absent or null. A `target: ~` used to read as the class `~`, and
    /// `target: null` as the class `null`, where the SDK and `edge-target-not-a-string` both
    /// read a null as no target at all (#2707).
    #[serde(default, deserialize_with = "absent_when_null")]
    pub target: String,
    /// `out` when instances of this class author the link, `in` when the other side does.
    #[serde(default)]
    pub direction: Option<String>,
    /// What the relationship means, as the class writes it. `graph` serialises it; nothing
    /// else reads it. Here rather than in `cmd/graph.rs` for [`ClassProperty::description`]'s
    /// reason.
    #[serde(default)]
    pub description: String,
    /// The bound on how many nodes an instance links to by this relationship, as written
    /// (RFC-0072). `None` when the key is absent or null, which is unchecked.
    ///
    /// Kept as the raw value, not a string, so a value of the wrong shape survives the read
    /// for `edge-cardinality-invalid` to report. [`Class::edge_groups`] judges it.
    #[serde(default)]
    pub cardinality: Option<yidam_core::yaml::Value>,
    /// `acyclic:` as written (RFC-0089). Kept raw for the reason `cardinality` is: a boolean
    /// `true` and a group name both declare the relationship loop-free, a strictly typed field
    /// would refuse one of them or a malformed value with the whole header, and
    /// [`ClassEdge::acyclic_declared`] is the one place that reads it.
    #[serde(default)]
    pub acyclic: Option<yidam_core::yaml::Value>,
    /// `qualifiers:` as written (RFC-0097): the closed values a link of this relationship may
    /// carry. Kept raw for the reason `cardinality` is, and [`ClassEdge::qualifier_verdict`] is
    /// the one place that reads it.
    #[serde(default)]
    pub qualifiers: Option<yidam_core::yaml::Value>,
}

/// How one edge entry declares its relationship loop-free (RFC-0089, amended by #2382).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acyclic<'a> {
    /// `acyclic: true`: the relationship is walked alone, as a group of one.
    Alone,
    /// `acyclic: <group>`: walked as one order with every relationship naming the same group.
    Group(&'a str),
}

impl ClassEdge {
    /// How this entry declares its relationship loop-free, or `None` when it does not:
    /// `true` is [`Acyclic::Alone`], and a string [`yidam_core::ontology::is_acyclic_group`]
    /// accepts is [`Acyclic::Group`]. `false`, absence and every other value are unchecked, as
    /// the SDKs read them (RFC-0089 §1).
    pub fn acyclic_declared(&self) -> Option<Acyclic<'_>> {
        match &self.acyclic {
            Some(yidam_core::yaml::Value::Bool(true)) => Some(Acyclic::Alone),
            Some(yidam_core::yaml::Value::String(s))
                if yidam_core::ontology::is_acyclic_group(s) =>
            {
                Some(Acyclic::Group(s))
            }
            _ => None,
        }
    }

    /// Whether this entry says instances of its [`Self::target`] may author the link onto the
    /// class that declares it: the receiving end's declaration (#3169).
    ///
    /// The arms of [`authored_relationships`]: `in` says so, `out` does not, and an entry with no
    /// direction names both ends as authors.
    pub fn is_received(&self) -> bool {
        self.direction.as_deref() != Some("out")
    }

    /// Whether this entry licenses an instance of `author` to link onto the declaring class. An
    /// entry with no `target` names no class, so it licenses every one.
    pub fn receives_from(&self, author: &str) -> bool {
        self.is_received() && (self.target.is_empty() || self.target == author)
    }

    /// Whether this entry declares its relationship loop-free, by `true` or by a group.
    pub fn declares_acyclic(&self) -> bool {
        self.acyclic_declared().is_some()
    }
}
/// One class's edge declarations, which is all the source-class derivation reads.
///
/// A view rather than a `&[Class]` because the derivation has two callers holding different
/// things: the checks hold parsed [`Class`]es from disk, and [`crate::cmd::lint::history`] holds class
/// blobs replayed out of git. One derivation over a shape both can produce is what stops
/// them disagreeing about which classes are exempt — which they would, silently, and the
/// replay's own doc comment already promised they would not.
pub struct EdgeView<'a> {
    pub name: &'a str,
    pub edges: &'a [ClassEdge],
}
/// Classes the ontology says nothing points at.
///
/// Instances of such a class have no inbound edges *by design*, so reporting them as orphans
/// is reporting the ontology working. In a derived repository this was 17 of 35 `orphan-in`
/// findings — every `person` and every `boundary-case` — and the noise is why the check's own
/// rationale had already conceded it was "worth seeing, not worth blocking on". The corpus
/// was not the thing that needed to change.
///
/// # Both ends of the edge, which is the correction
///
/// This used to read one class at a time: a source class was one declaring edges, none of
/// them `direction: in`. That reads half the ontology. `B: {relationship: r, target: A,
/// direction: out}` is a declaration that instances of `B` point at instances of `A` — the
/// same fact as `A: {..., direction: in}`, stated from the authoring end, and
/// [`ClassEdge::target`] is documented as "the class at the *other* end, **whichever end
/// authors the link**".
///
/// Reading only a class's own list therefore treated its silence about inbound edges as a
/// positive declaration that nothing points at it, while the ontology said elsewhere that
/// something does. That is the inverse of the over-read `GRAPH.md` warns about, and it was
/// measured: in `examples/streamflow` all three classes derived as source classes, so
/// `orphan-in` could not fire anywhere in the corpus yidam ships to teach people — while
/// `gage` declared `sources-from → concept, direction: out` the whole time.
///
/// # What it does not change
///
/// **A class that declares no edges at all is still not a source class.** It has said
/// nothing about its shape, and reading silence as a declaration would exempt every instance
/// in a corpus whose ontology has not been filled in — silencing the check exactly where
/// there is least reason to trust the graph.
///
/// **A declaration with no `direction` exempts neither end.** It says a relationship exists
/// and not which way it runs, and exempting on it would be reading an ambiguous declaration
/// in the one direction that silences findings. No measured corpus has one — A, B and C
/// declare a direction on all 254 edges between them — so this costs nothing today and is
/// the safe reading when it stops being free.
///
/// **A self-edge does not make a class pointed at.** `reach -downstream-of-> reach` says
/// instances relate to each other; it cannot say every instance is cited, because any
/// acyclic self-relation has an endpoint that is not. Reading it either way is wrong in one
/// direction, so it is read neither way — which is also exactly what the one-sided
/// derivation did, making this correction change only the cross-class case it is about.
/// Measured: with self-edges counted, the terminal reach of `examples/streamflow`'s
/// `downstream-of` chain becomes a finding, and every river has one.
///
/// # One derivation, and it is the SDK's
///
/// The rules above are [`yidam_core::ontology::source_classes`]'s, and this calls it: the
/// CLI's own copy of them is gone (#2707). `lint` reads a class through [`ClassEdge`] and
/// `schema`, the MCP server and `migrate` read it through the SDK's `OntologyEdge`, and the
/// derivation was written once for each under one set of documented rules, with no test
/// holding the two together. What is handed over is each edge's `target` and `direction` as
/// [`ClassEdge`] read them, which is all the derivation reads.
pub fn source_classes(view: &[EdgeView<'_>]) -> HashSet<String> {
    yidam_core::ontology::source_classes(&as_contracts(view))
        .into_iter()
        .collect()
}

/// Each view as the SDK's class model, carrying what its derivations over `direction:` read:
/// the class name, and each edge's relationship, target and direction. An absent `direction`
/// is the SDK's empty one, which it reads as [`pointed_classes`] reads `None`.
fn as_contracts(view: &[EdgeView<'_>]) -> Vec<yidam_core::ontology::OntologyClass> {
    view.iter()
        .map(|v| yidam_core::ontology::OntologyClass {
            name: v.name.to_string(),
            edges: v
                .edges
                .iter()
                .map(|e| yidam_core::ontology::OntologyEdge {
                    relationship: e.relationship.clone(),
                    target: e.target.clone(),
                    direction: e.direction.clone().unwrap_or_default(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        })
        .collect()
}

/// Every class the ontology says something points at, from whichever end said it.
///
/// The reading of `direction:` lives here and nowhere else. It is the half of
/// [`source_classes`] that is a fact about the *ontology* rather than about which classes are
/// exempt from a check, and it has a second caller — `history::expectations_of`,
/// which asks the same question of a class that declares no edges of its own.
///
/// **It is one function because it was two.** The replay used to answer "is anything pointed
/// at this class" with `edges.iter().any(|e| e.target == name)`, which is direction-blind: a
/// class `C` named as the `target` of `D`'s `direction: in` declaration read as targeted,
/// when what that declaration says is that `C` points at `D`. `C` then scored against
/// `uncited == 0` — the exact state `meets_expectation: null` exists to represent, on a class
/// that had declared nothing at all (#659). The two readings could drift because the rule was
/// written twice; it is now written once.
///
/// The three arms are argued for on [`source_classes`], and they are the same arms: `in` on a
/// class points at that class, `out` points at its target, and a declaration with no
/// direction says a relationship exists without saying which way it runs, so it names both
/// ends. A self-edge names neither.
pub fn pointed_classes<'a>(view: &[EdgeView<'a>]) -> HashSet<&'a str> {
    let mut pointed: HashSet<&str> = HashSet::new();
    for v in view {
        for e in v.edges.iter().filter(|e| e.target != v.name) {
            match e.direction.as_deref() {
                Some("in") => {
                    pointed.insert(v.name);
                }
                Some("out") => {
                    pointed.insert(e.target.as_str());
                }
                _ => {
                    pointed.insert(v.name);
                    pointed.insert(e.target.as_str());
                }
            }
        }
    }
    pointed
}

/// The relationships the ontology says each class's instances author, by class.
///
/// The other half of [`pointed_classes`], read with the same three arms from the other end:
/// `out` on a class is authored by that class, `in` is authored by its target, and a
/// declaration with no direction names both ends. A self-edge authors nothing here for the
/// reason it points at nothing there — `reach -downstream-of-> reach` holds for every reach but
/// the terminal one, and every river has one.
///
/// A class the ontology says authors nothing has no entry.
pub fn authored_relationships<'a>(view: &[EdgeView<'a>]) -> HashMap<&'a str, BTreeSet<&'a str>> {
    let mut authored: HashMap<&str, BTreeSet<&str>> = HashMap::new();
    for v in view {
        for e in v.edges.iter().filter(|e| e.target != v.name) {
            let rel = e.relationship.as_str();
            match e.direction.as_deref() {
                Some("in") => {
                    authored.entry(e.target.as_str()).or_default().insert(rel);
                }
                Some("out") => {
                    authored.entry(v.name).or_default().insert(rel);
                }
                _ => {
                    authored.entry(v.name).or_default().insert(rel);
                    authored.entry(e.target.as_str()).or_default().insert(rel);
                }
            }
        }
    }
    authored
}

/// Classes the ontology says point at nothing: the converse of [`source_classes`].
///
/// An instance of such a class links to its class and to nothing else *by design* — a
/// `jurisdiction` other classes are appropriated in, a `party` other classes name — so
/// reporting it under `only-instance-of` would report the ontology working. Measured over
/// sixteen derived corpora (2,772 nodes, 2026-09-29): 79 nodes link only to their class, and
/// 28 of them are instances of a class derived here.
///
/// **Either end may say it, which is where this departs from [`source_classes`].** A class is
/// a sink when the ontology names it in some declaration — its own `edges:`, or another
/// class's edge that points at it — and names it as the author of none. `party` in
/// `examples/property` writes `edges: []` while `instrument` declares `grantor` and `grantee`
/// at it, `direction: out`: the ontology has said parties are pointed at and author nothing,
/// and reading the empty list alone would call that silence. The widening is free on the
/// sixteen corpora above — the same 28 nodes either way.
///
/// What stays refused: a class no declaration mentions has said nothing and is **not** a
/// sink, and a declaration with no direction names both ends as authors, so it exempts
/// neither.
pub fn sink_classes(view: &[EdgeView<'_>]) -> HashSet<String> {
    let authored = authored_relationships(view);
    let pointed = pointed_classes(view);
    view.iter()
        .filter(|v| !v.edges.is_empty() || pointed.contains(v.name))
        .filter(|v| !authored.contains_key(v.name))
        .map(|v| v.name.to_string())
        .collect()
}

/// The [`EdgeView`]s of a parsed ontology.
pub fn edge_views(classes: &[Class]) -> Vec<EdgeView<'_>> {
    classes
        .iter()
        .map(|c| EdgeView {
            name: c.name.as_str(),
            edges: &c.edges,
        })
        .collect()
}
/// A string, or the empty one where the value is null.
fn absent_when_null<'de, D: serde::Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(<Option<String> as serde::Deserialize>::deserialize(d)?.unwrap_or_default())
}

/// `edges:` as written, less its null entries.
///
/// **An entry that is not a mapping is no edge**, which is the rule
/// [`yidam_core::ontology::parse_class`] documents and the three SDKs read by. A null entry, a
/// `-` with nothing after it, used to read here as an edge with no relationship, no target and
/// no direction. [`pointed_classes`] reads a declaration with no direction as naming both ends,
/// so the stray dash told `lint` that something points at the class while `schema`'s reading
/// said the class declared no such edge: one file, two sets of source classes, and no finding
/// naming the dash (#2707). Any other entry that is not a mapping is still refused with the
/// whole file, as it was, and `malformed-yaml` names it.
fn declared_edges<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<ClassEdge>, D::Error> {
    let entries = <Vec<Option<ClassEdge>> as serde::Deserialize>::deserialize(d)?;
    Ok(entries.into_iter().flatten().collect())
}
#[derive(Debug, Default, serde::Deserialize)]
struct ClassFields {
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    properties: Vec<ClassProperty>,
    #[serde(default, deserialize_with = "declared_edges")]
    edges: Vec<ClassEdge>,
    #[serde(default)]
    edge_policy: Option<String>,
    #[serde(default)]
    outgoing: Option<String>,
    #[serde(default)]
    max_lines: Option<usize>,
    #[serde(default)]
    prose: Vec<String>,
    #[serde(default)]
    interval: Option<Interval>,
    #[serde(default)]
    implemented_by: Option<String>,
    #[serde(default)]
    foundational_type: Option<FoundationalType>,
    /// The three spellings that were never read by anything. Deserialized only so
    /// [`crate::cmd::lint::checks::foundational_field_misspelled`] can see them — `bootstrap.md` told authors to write
    /// `bfo_type:` for its whole life, and `additionalProperties: true` on the class body
    /// meant a corpus that believed it never heard otherwise. See #613.
    #[serde(default)]
    bfo_type: Option<yidam_core::yaml::Value>,
    #[serde(default)]
    ufo_type: Option<yidam_core::yaml::Value>,
    #[serde(default)]
    bfo_anchor: Option<String>,
    /// Any shape at all: a `metrics:` that is not a list reads as none, and is not a reason
    /// to call the class malformed. See [`Class::metrics`].
    #[serde(default)]
    metrics: Option<yidam_core::yaml::Value>,
    /// Any shape at all, for `metrics`' reason. See [`Class::aliases`].
    #[serde(default)]
    aliases: Option<yidam_core::yaml::Value>,
    /// Any shape at all. See [`Class::alias_properties`].
    #[serde(default)]
    alias_properties: Option<yidam_core::yaml::Value>,
}
/// A class's foundational alignment: which upper ontology, which type in it, and optionally
/// the IRI that type has there.
///
/// `iri` is optional because the alignment is worth stating even when nobody has looked the
/// IRI up, and because deriving one from `type` would mean shipping a BFO and gUFO term table
/// in the binary — a second copy of somebody else's vocabulary, wrong the moment they revise
/// it. When it is present `export-rdf` emits `skos:exactMatch`; when it is absent the
/// ontology and type still reach RDF as literals, which is what `bfo_anchor:` never did for
/// a UFO-aligned corpus.
#[derive(Debug, Default, Clone, serde::Deserialize)]
pub struct FoundationalType {
    #[serde(default)]
    pub ontology: String,
    #[serde(default, rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub iri: Option<String>,
}
/// What one class file says, as [`Class::parse`] builds a [`Class`] from it.
struct Reading {
    fields: ClassFields,
    malformed: Option<String>,
    targets_not_strings: Option<Vec<(String, yidam_core::yaml::Value)>>,
}

impl Reading {
    /// The file's text, in as few parses as say what two parses said (#2743).
    ///
    /// Two readings are owed. The SDK's is a verdict: [`yidam_core::ontology::parse_class`]
    /// parses the text into a tree, and refuses exactly a text that is not YAML and a tree
    /// that is neither a mapping nor null. The CLI's is [`ClassFields`]. So the text is parsed
    /// into a tree here, once, and then:
    ///
    /// - **A mapping** is a text the SDK reads. The fields are read out of the tree where
    ///   [`Self::from_tree`] vouches for that, which is one parse in all. Where it does not,
    ///   the CLI's reading parses the text as it always did, which is two, and its message is
    ///   the one reported, as it always was.
    /// - **Anything else** goes to [`Self::twice`], the reading as it was, untouched: a text
    ///   that is not YAML, a tree that is not a mapping, and the empty document.
    fn of(name: &str, text: &str) -> Self {
        let doc = match yidam_core::yaml::from_str(text) {
            Ok(doc @ yidam_core::yaml::Value::Mapping(_)) => doc,
            _ => {
                let (fields, malformed) = Self::twice(name, text);
                return Self {
                    fields,
                    malformed,
                    targets_not_strings: None,
                };
            }
        };
        let targets = targets_not_strings(&doc);
        let (fields, malformed) = match Self::from_tree(doc) {
            Some(fields) => (fields, None),
            None => super::parse_or_default(text),
        };
        Self {
            fields,
            targets_not_strings: malformed.is_none().then_some(targets),
            malformed,
        }
    }

    /// The reading [`Class::parse`] made before #2743, in two parses of the text: the CLI's
    /// own, into [`ClassFields`], and then the SDK's, for its verdict alone. The CLI's message
    /// comes first when both readings fail.
    fn twice(name: &str, text: &str) -> (ClassFields, Option<String>) {
        let (mut fields, mut malformed): (ClassFields, _) = super::parse_or_default(text);
        if malformed.is_none() {
            // Refused by the SDK alone, it is read as empty, as `parse_or_default` reads a
            // document it could not read itself.
            if let Err(e) = yidam_core::ontology::parse_class(name, text) {
                fields = ClassFields::default();
                malformed = Some(e.reason().to_string());
            }
        }
        (fields, malformed)
    }

    /// The fields of a class document read out of its tree, or `None` where the tree cannot
    /// vouch that the text reads to the same fields.
    ///
    /// **Reading a tree is the stricter of the two, and that is what makes this safe.** Read
    /// from text, `label: 5` is the string `5`: the parser hands a scalar over as whatever is
    /// asked for. Read from the tree it is a number where a string is asked for, and refused.
    /// A string comes only from a string, a boolean from a boolean and a field name from a
    /// string key. So wherever the tree reads, each scalar had the type its field asks for
    /// and the text reads to the same fields. Wherever it does not, the text is read.
    ///
    /// **A number is the exception, so a tree that holds one is not read.** A number in a
    /// tree has lost how it was written: `max_lines: -0` is `0` there, and read from text it
    /// is refused, because `-0` is no unsigned number. Few class files hold a number at all.
    ///
    /// [`Class::reads_as_twice`] compares this with [`Self::twice`], and the tests and the
    /// fuzz target for class files hold every input they have to it.
    fn from_tree(doc: yidam_core::yaml::Value) -> Option<ClassFields> {
        if holds_a_number(&doc) {
            return None;
        }
        yidam_core::yaml::from_value(doc).ok()
    }
}

/// Whether a number is anywhere in the tree, as a value or as a key.
fn holds_a_number(value: &yidam_core::yaml::Value) -> bool {
    use yidam_core::yaml::Value;
    match value {
        Value::Number(_) => true,
        Value::Null | Value::Bool(_) | Value::String(_) => false,
        Value::Sequence(items) => items.iter().any(holds_a_number),
        Value::Mapping(map) => map
            .iter()
            .any(|(k, v)| holds_a_number(k) || holds_a_number(v)),
        Value::Tagged(tagged) => holds_a_number(&tagged.value),
    }
}

/// Each `edges:` entry of a class document whose `target` is written and is not a string, as
/// its relationship and the target. A null target is absent, and is not one.
pub(crate) fn targets_not_strings(
    doc: &yidam_core::yaml::Value,
) -> Vec<(String, yidam_core::yaml::Value)> {
    use yidam_core::yaml::Value;
    let Some(Value::Sequence(entries)) = doc.get("edges") else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|e| {
            let target = e.get("target")?;
            if matches!(target, Value::Null | Value::String(_)) {
                return None;
            }
            let relationship = e
                .get("relationship")
                .and_then(Value::as_str)
                .unwrap_or_default();
            Some((relationship.to_string(), target.clone()))
        })
        .collect()
}

impl Class {
    /// The class a `<class>.ont.yml` path names: its file stem.
    ///
    /// Split out of [`Self::parse`] because `lint::history` needs the answer for a class blob
    /// it is *removing* from the ontology, where there is no text to parse and so no `Class`
    /// to read [`Self::name`] off. That call site derived the stem itself until #1116 — a
    /// second expression for the question this whole type exists to answer once.
    pub(crate) fn name_of(rel: &str) -> String {
        Path::new(rel)
            .file_name()
            .map(|f| f.to_string_lossy().replace(".ont.yml", ""))
            .unwrap_or_default()
    }

    /// Build one from a class file's bytes and the path it came from.
    ///
    /// Shared with `query::at`, which reconstructs classes from git blobs rather than from a
    /// walk. Two builders would be two answers to what a class *is* — and the one used less
    /// often is the one that would quietly stop reading `edge_policy`, which is the field the
    /// whole typecheck ladder turns on.
    ///
    /// It takes the *text* and deserializes here rather than taking a parsed [`ClassFields`],
    /// so that [`Self::text`] and the fields cannot come from different strings. A caller
    /// holding both could pass a mismatched pair, and nothing would say so.
    ///
    /// **One verdict on whether a class file parses (#1636).** `malformed` is the CLI's own
    /// reading's failure, or else the SDK's: [`yidam_core::ontology::parse_class`] refuses a
    /// document that is not one YAML mapping. `lint`'s `malformed-yaml`, `schema`, the MCP
    /// server and `migrate` all read this field, so no route treats as an empty class a file
    /// another route reports as unreadable. The CLI's message comes first when both fail.
    ///
    /// **One parse of the text, where one can say both (#2743).** See [`Reading::of`].
    pub(crate) fn parse(rel: impl Into<String>, text: impl Into<String>) -> Self {
        let rel = rel.into();
        let text = text.into();
        let name = Self::name_of(&rel);
        let Reading {
            fields,
            malformed,
            targets_not_strings,
        } = Reading::of(&name, &text);
        Self {
            name,
            rel,
            text,
            label: fields.label.unwrap_or_default(),
            description: fields.description.unwrap_or_default(),
            properties: fields.properties,
            edges: fields.edges,
            edge_policy: EdgePolicy::parse(fields.edge_policy.as_deref()),
            outgoing_optional: fields.outgoing.as_deref() == Some("optional"),
            max_lines: fields.max_lines,
            prose: fields
                .prose
                .into_iter()
                .map(|k| k.trim().to_string())
                .filter(|k| !k.is_empty())
                .collect(),
            interval: fields.interval,
            // Trimmed, and an empty declaration read as none: `implemented_by: ""` is a
            // field somebody started and did not finish, and gating a build on it would
            // report a class against a type name that cannot match anything.
            implemented_by: fields
                .implemented_by
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty()),
            foundational_type: fields.foundational_type,
            dead_alignment_fields: [
                fields.bfo_type.is_some().then_some("bfo_type"),
                fields.ufo_type.is_some().then_some("ufo_type"),
                fields.bfo_anchor.is_some().then_some("bfo_anchor"),
            ]
            .into_iter()
            .flatten()
            .collect(),
            metrics: match fields.metrics {
                Some(yidam_core::yaml::Value::Sequence(entries)) => entries,
                _ => vec![],
            },
            aliases: fields.aliases,
            alias_properties: fields.alias_properties,
            malformed,
            targets_not_strings,
        }
    }

    /// Whether `text` reads through [`Class::parse`] as it read in two parses before #2743:
    /// `Err` with both readings where it does not.
    ///
    /// The claim [`Reading::of`] rests on, asked of one text. The tests ask it of every class
    /// file this repository tracks and of a battery of odd ones, and the fuzz target asks it
    /// of whatever it is given.
    #[cfg(any(test, fuzzing))]
    pub(crate) fn reads_as_twice(text: &str) -> Result<(), String> {
        let now = Reading::of("class", text);
        let (fields, malformed) = Reading::twice("class", text);
        let now = format!("{:?}, malformed: {:?}", now.fields, now.malformed);
        let was = format!("{fields:?}, malformed: {malformed:?}");
        if now == was {
            Ok(())
        } else {
            Err(format!(
                "it reads as\n{now}\nand in two parses read as\n{was}"
            ))
        }
    }

    /// The class as it is, with [`Self::malformed`] under the line that explains it where the pin
    /// at `pin` names a later release (#2749). `interval:` is the one table of a class file that
    /// refuses a key it does not know.
    pub(crate) fn explained(mut self, pin: &crate::newer::PinAt) -> Self {
        self.malformed = self.malformed.map(|said| {
            let newer = crate::newer::cause(said.as_str(), pin);
            crate::newer::explain_text(said, newer)
        });
        self
    }

    /// The class as the SDK publishes it: [`yidam_core::ontology::parse_class`] over this
    /// file's text, named by [`Self::name`], the stem.
    ///
    /// **The one reading the public routes take (#1636).** `schema` compiles it, the MCP
    /// server answers `licensed_edges` from it, and `migrate` plans against it. Each once
    /// called the SDK itself and read an unparseable file as a class declaring nothing.
    /// An error, with the reason, whenever [`Self::malformed`] is set.
    pub(crate) fn contract(&self) -> Result<yidam_core::ontology::OntologyClass, String> {
        if let Some(reason) = &self.malformed {
            return Err(reason.clone());
        }
        yidam_core::ontology::parse_class(&self.name, &self.text)
            .map_err(|e| e.reason().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn classes(pairs: &[(&str, &str)]) -> Vec<Class> {
        pairs
            .iter()
            .map(|(name, yaml)| Class::parse(format!(".yidam/corpus/{name}.ont.yml"), *yaml))
            .collect()
    }

    /// Every directory of class files this repository tracks, each file as its path and its
    /// text: the examples, the conformance cases, the parity corpora and the fixtures. Read
    /// from git, as every walk of this repository is.
    fn shipped_ontologies() -> Vec<(String, Vec<(String, String)>)> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut by_dir: std::collections::BTreeMap<String, Vec<(String, String)>> =
            std::collections::BTreeMap::new();
        for rel in crate::tracked::list(&root).unwrap() {
            if !rel.ends_with(".ont.yml") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(root.join(&rel)) else {
                continue;
            };
            let dir = rel.rsplit_once('/').map_or("", |(d, _)| d).to_string();
            by_dir.entry(dir).or_default().push((rel, text));
        }
        by_dir.into_iter().collect()
    }

    /// The source classes an SDK consumer derives: the SDK's reading of each file,
    /// [`yidam_core::ontology::parse_class`], and the SDK's derivation over it. A file the SDK
    /// refuses is no class, as it is for `schema`.
    fn sdk_source_classes(files: &[(String, String)]) -> HashSet<String> {
        let contracts: Vec<_> = files
            .iter()
            .filter_map(|(rel, text)| {
                yidam_core::ontology::parse_class(&Class::name_of(rel), text).ok()
            })
            .collect();
        yidam_core::ontology::source_classes(&contracts)
            .into_iter()
            .collect()
    }

    /// **`lint` and `schema` derive one set of source classes from every ontology this
    /// repository ships** (#2707). `lint` reads a class file through [`ClassEdge`], and
    /// `schema`, the MCP server and `migrate` read it through the SDK's `OntologyEdge`. The
    /// derivation is the SDK's for both; this holds the two readings under it together, file by
    /// file and then ontology by ontology.
    #[test]
    fn lint_and_schema_derive_the_same_source_classes_from_every_shipped_ontology() {
        let ontologies = shipped_ontologies();
        let examples = ontologies
            .iter()
            .filter(|(dir, _)| dir.starts_with("examples/"))
            .count();
        assert!(
            examples >= 11 && ontologies.len() >= 80,
            "{examples} example ontologies of {} found: the walk reads less than it did",
            ontologies.len()
        );
        let mut exempting = 0;
        // The files whose edges the two models read apart, which is one state and a reported
        // one: a `target:` that is written and is not a string. `lint` keeps the scalar as
        // written, the SDK reads it as absent, and `edge-target-not-a-string` is an error
        // that says so. Its own test holds it to every such spelling.
        let mut apart = Vec::new();
        for (dir, files) in &ontologies {
            let classes: Vec<Class> = files
                .iter()
                .map(|(rel, text)| Class::parse(rel.clone(), text.clone()))
                .collect();
            let before = apart.len();
            for c in &classes {
                let Ok(contract) = c.contract() else {
                    assert!(
                        c.malformed.is_some(),
                        "{}: no contract, and no reason",
                        c.rel
                    );
                    assert!(c.edges.is_empty(), "{}: refused, and read", c.rel);
                    continue;
                };
                assert_eq!(c.edges.len(), contract.edges.len(), "{}", c.rel);
                for (l, s) in c.edges.iter().zip(&contract.edges) {
                    assert_eq!(l.relationship, s.relationship, "{}", c.rel);
                    assert_eq!(
                        l.direction.as_deref().unwrap_or_default(),
                        s.direction,
                        "{}",
                        c.rel
                    );
                    if l.target != s.target {
                        assert!(s.target.is_empty(), "{}: two targets", c.rel);
                        apart.push(c.rel.clone());
                    }
                }
            }
            let by_lint = source_classes(&edge_views(&classes));
            if apart.len() == before {
                assert_eq!(
                    by_lint,
                    sdk_source_classes(files),
                    "{dir}: `lint` and the SDK derive different source classes"
                );
            }
            exempting += usize::from(!by_lint.is_empty());
        }
        assert!(
            exempting >= 11,
            "{exempting} ontologies have a source class: the comparison is of empty sets"
        );
        assert_eq!(
            apart,
            [
                "yidam/cli/tests/fixtures/findings-corpus/declarations/.yidam/corpus/edge-target-not-a-string.ont.yml",
                "yidam/sdks/conformance/cases/edge-target-not-a-string/repo/.yidam/corpus/report.ont.yml",
            ],
            "the files written to show `edge-target-not-a-string`, and no other"
        );
    }

    /// **One parse reads what two parses read, over every class file this repository tracks**
    /// (#2743), and it is the one parse that reads nearly all of them: a count of the files
    /// that fell back to two is held, so that a change which sent every file there, and made
    /// this comparison of nothing, fails here.
    #[test]
    fn one_parse_reads_every_shipped_class_file_as_two_parses_do() {
        let (mut files, mut once) = (0, 0);
        for (_, ontology) in shipped_ontologies() {
            for (rel, text) in ontology {
                if let Err(apart) = Class::reads_as_twice(&text) {
                    panic!("{rel}: {apart}");
                }
                files += 1;
                let tree: Option<yidam_core::yaml::Value> = yidam_core::yaml::from_str(&text).ok();
                once += usize::from(tree.and_then(Reading::from_tree).is_some());
                let read = Class::parse(rel.clone(), text.clone());
                assert_eq!(
                    read.targets_not_strings.is_some(),
                    read.malformed.is_none() && !text.trim().is_empty(),
                    "{rel}"
                );
            }
        }
        assert!(files >= 120, "{files} class files found");
        assert!(
            files - once <= 12,
            "{} of {files} class files were read in two parses",
            files - once
        );
    }

    /// The spellings where reading a tree and reading text could come apart, each through
    /// both. Reading the tree must either agree with the text or decline, and which of the
    /// two it does is not asserted here: only that it never reads something else.
    ///
    /// The scalars are the hazard. Read from text a scalar is whatever its field asks for;
    /// read from the tree it already has a type. So each typed leaf of a class file is
    /// written here as every kind of scalar: a string field as a number, a boolean, a null
    /// and a tagged value, a number field in each radix and sign, a boolean in each case.
    #[test]
    fn one_parse_never_reads_a_class_file_differently_from_two() {
        let scalars = [
            "plain",
            "\"quoted\"",
            "'single'",
            "5",
            "05",
            "0x10",
            "0X10",
            "0o17",
            "0b11",
            "+5",
            "-5",
            "5.0",
            "1e3",
            "1_000",
            ".inf",
            ".nan",
            "true",
            "True",
            "TRUE",
            "false",
            "yes",
            "no",
            "on",
            "off",
            "y",
            "n",
            "~",
            "null",
            "Null",
            "NULL",
            "",
            "\"\"",
            "\"null\"",
            "'~'",
            "\"true\"",
            "\"5\"",
            "!!str 5",
            "!!int \"5\"",
            "!!bool \"true\"",
            "!!binary aGVsbG8=",
            "!custom tagged",
            "!!null ''",
            "!!float 5",
            "[a, b]",
            "[]",
            "{a: b}",
            "{}",
            "&anchor value",
            "2024-01-01",
            "12:30",
            "|\n    block\n",
            ">\n    folded\n    text\n",
            "99999999999999999999999999",
            "-0",
            "0.0",
            "1.",
            "'multi\n    line'",
            "\"esc\\tape\"",
            "\"\\u00e9\"",
            "é",
            "- item",
        ];
        let places = [
            "label: {}\n",
            "description: {}\n",
            "edge_policy: {}\n",
            "outgoing: {}\n",
            "max_lines: {}\n",
            "implemented_by: {}\n",
            "bfo_type: {}\n",
            "bfo_anchor: {}\n",
            "metrics: {}\n",
            "aliases: {}\n",
            "alias_properties: {}\n",
            "prose: {}\n",
            "prose:\n  - {}\n",
            "properties: {}\n",
            "edges: {}\n",
            "interval: {}\n",
            "foundational_type: {}\n",
            "unknown_key: {}\n",
            "{}: value\n",
            "interval:\n  start: {}\n  end: until\n",
            "interval:\n  start: from\n  end: until\n  capacity: {}\n",
            "interval:\n  start: from\n  end: until\n  unknown: {}\n",
            "foundational_type:\n  ontology: {}\n  type: t\n  iri: {}\n",
            "properties:\n  - {}\n",
            "properties:\n  - name: {}\n    type: {}\n",
            "properties:\n  - name: p\n    required: {}\n    prose: {}\n",
            "properties:\n  - name: p\n    retrievable: {}\n    unit: {}\n",
            "properties:\n  - name: p\n    values: {}\n    items: {}\n",
            "properties:\n  - name: p\n    values:\n      - {}\n",
            "properties:\n  - name: p\n    fields:\n      - name: {}\n        type: string\n",
            "properties:\n  - name: p\n    {}: value\n",
            "edges:\n  - {}\n",
            "edges:\n  - relationship: {}\n    target: {}\n",
            "edges:\n  - relationship: r\n    direction: {}\n    description: {}\n",
            "edges:\n  - relationship: r\n    cardinality: {}\n    acyclic: {}\n",
            "edges:\n  - relationship: r\n    qualifiers: {}\n",
            "edges:\n  - relationship: r\n    {}: value\n",
        ];
        let (mut texts, mut once) = (0, 0);
        let mut apart = Vec::new();
        let mut ask = |text: &str| {
            if let Err(how) = Class::reads_as_twice(text) {
                apart.push(format!("{text:?}: {how}"));
            }
            texts += 1;
            let tree: Option<yidam_core::yaml::Value> = yidam_core::yaml::from_str(text).ok();
            once += usize::from(
                tree.filter(|t| t.is_mapping())
                    .and_then(Reading::from_tree)
                    .is_some(),
            );
        };
        for place in places {
            for scalar in scalars {
                ask(&place.replace("{}", scalar));
            }
        }
        // Whole documents: the shapes a class file is refused for, and the ones YAML has that
        // a class file has no use for.
        for text in [
            "",
            "---\n",
            "# only a comment\n",
            "~\n",
            "just words\n",
            "- a\n- b\n",
            "label: one\n---\nlabel: two\n",
            "label: one\nlabel: two\n",
            "unknown: 1\nunknown: 2\n",
            "edges:\n  - relationship: r\n    nested: {a: 1, a: 2}\n",
            "label: \"unclosed\n",
            "label: [unclosed\n",
            "\tlabel: tab\n",
            "label: &a shared\ndescription: *a\n",
            "label: *missing\n",
            "base: &b\n  relationship: r\n  target: t\nedges:\n  - *b\n  - <<: *b\n    direction: out\n",
            "!tagged\nlabel: l\n",
            "? [a, b]\n: complex\nlabel: l\n",
            "2024: year\ntrue: flag\n~: nothing\nlabel: l\n",
            "0: zero\n1: one\nlabel: l\n",
            "label: l\n...\n",
            "%YAML 1.2\n---\nlabel: l\n",
            "{label: l, edges: [{relationship: r, target: t, direction: out}]}\n",
            "edges:\n  - [r, t, out]\n",
            "interval: [from, until]\n",
            "properties:\n  - [p, string]\n",
        ] {
            ask(text);
        }
        assert!(apart.is_empty(), "{}", apart.join("\n\n"));
        assert!(texts > 2000, "{texts} texts asked");
        // Most of the battery is odd on purpose, and is declined. Some of it must be read by
        // the one parse, or nothing here compares two readings.
        assert!(once > 300, "the one parse read {once} of {texts} texts");
    }

    /// Every class the SDK's derivation reads as pointed at, asked of it the only way it
    /// answers: each named class is given a self-edge, which points at nothing, so that none
    /// is silent, and whatever is then not a source class is pointed at.
    fn pointed_by_the_sdk(view: &[EdgeView<'_>]) -> HashSet<String> {
        let mut names: BTreeSet<&str> = view.iter().map(|v| v.name).collect();
        names.extend(
            view.iter()
                .flat_map(|v| v.edges.iter().map(|e| e.target.as_str())),
        );
        let mut contracts = as_contracts(view);
        let declared: HashSet<String> = contracts.iter().map(|c| c.name.clone()).collect();
        contracts.extend(names.iter().filter(|n| !declared.contains(**n)).map(|n| {
            yidam_core::ontology::OntologyClass {
                name: (*n).to_string(),
                ..Default::default()
            }
        }));
        for c in &mut contracts {
            c.edges.push(yidam_core::ontology::OntologyEdge {
                relationship: "itself".into(),
                target: c.name.clone(),
                direction: "out".into(),
                ..Default::default()
            });
        }
        let sources = yidam_core::ontology::source_classes(&contracts);
        names
            .into_iter()
            .filter(|n| !sources.contains(*n))
            .map(str::to_string)
            .collect()
    }

    /// [`pointed_classes`] is the reading of `direction:` the CLI still holds, for
    /// `sink_classes` and the replay's expectations, which the SDK has no function for. It is
    /// held here to the SDK's reading, over every shipped ontology and over each arm.
    #[test]
    fn pointed_classes_reads_direction_as_the_sdk_derivation_does() {
        let arms = classes(&[
            (
                "out",
                "edges:\n  - relationship: r\n    target: a\n    direction: out\n",
            ),
            (
                "in",
                "edges:\n  - relationship: r\n    target: b\n    direction: in\n",
            ),
            ("unsaid", "edges:\n  - relationship: r\n    target: c\n"),
            (
                "odd",
                "edges:\n  - relationship: r\n    target: d\n    direction: Out\n",
            ),
            ("own", "edges:\n  - relationship: r\n    target: own\n"),
            ("silent", "label: Silent\n"),
        ]);
        let view = edge_views(&arms);
        let pointed: HashSet<String> = pointed_classes(&view)
            .into_iter()
            .map(str::to_string)
            .collect();
        assert_eq!(
            pointed,
            ["a", "in", "unsaid", "c", "odd", "d"]
                .map(str::to_string)
                .into(),
        );
        assert_eq!(pointed, pointed_by_the_sdk(&view));

        for (dir, files) in shipped_ontologies() {
            let parsed: Vec<Class> = files
                .into_iter()
                .map(|(rel, text)| Class::parse(rel, text))
                .collect();
            let view = edge_views(&parsed);
            let pointed: HashSet<String> = pointed_classes(&view)
                .into_iter()
                .map(str::to_string)
                .collect();
            assert_eq!(pointed, pointed_by_the_sdk(&view), "{dir}");
        }
    }

    /// **The difference #2707 found.** A null entry under `edges:` was an edge to `lint` and
    /// nothing to the SDK. With no direction it named both ends, so the class holding it read
    /// as pointed at, by itself: `reach` here stopped being a source class for `lint`, and
    /// `orphan-in` reported its instances, while the SDK went on exempting them. Measured on
    /// `examples/streamflow` with a `-` appended to `reach.ont.yml`: one `orphan-in` finding
    /// more, and nothing naming the dash.
    #[test]
    fn a_null_edge_entry_is_no_edge_to_either_model() {
        let files = [
            (
                ".yidam/corpus/reach.ont.yml".to_string(),
                "edges:\n  - relationship: measured-by\n    target: gage\n    direction: out\n  -\n  - ~\n"
                    .to_string(),
            ),
            (
                ".yidam/corpus/gage.ont.yml".to_string(),
                "edges:\n  - relationship: sources-from\n    target: concept\n    direction: out\n"
                    .to_string(),
            ),
        ];
        let parsed: Vec<Class> = files
            .iter()
            .map(|(rel, text)| Class::parse(rel.clone(), text.clone()))
            .collect();
        assert!(parsed.iter().all(|c| c.malformed.is_none()));
        assert_eq!(parsed[0].edges.len(), 1);
        assert_eq!(parsed[0].contract().unwrap().edges.len(), 1);
        let by_lint = source_classes(&edge_views(&parsed));
        assert_eq!(by_lint, HashSet::from(["reach".to_string()]));
        assert_eq!(by_lint, sdk_source_classes(&files));

        // Only null is dropped. Any other entry that is not a mapping is refused with the
        // file, in the words it always was.
        let refused = Class::parse(
            ".yidam/corpus/reach.ont.yml",
            "edges:\n  - just-a-string\n  - relationship: r\n    target: b\n",
        );
        assert_eq!(
            refused.malformed.as_deref(),
            Some("invalid type: string \"just-a-string\", expected struct ClassEdge at line 2, column 5")
        );
        // And an `edges:` that is null declares none, as it did.
        let none = Class::parse(".yidam/corpus/reach.ont.yml", "edges: ~\n");
        assert!(none.malformed.is_none() && none.edges.is_empty());
    }

    /// Either end may state who authors an edge, and each arm of `direction:` is read the way
    /// [`pointed_classes`] reads it from the other end.
    #[test]
    fn authorship_is_read_from_whichever_end_declares_it() {
        let cs = classes(&[
            (
                "gage",
                "edges:\n  - relationship: sources-from\n    target: concept\n    direction: out\n",
            ),
            (
                "fund",
                "edges:\n  - relationship: appropriated-in\n    target: jurisdiction\n    direction: in\n",
            ),
            ("jurisdiction", "edges: []\n"),
            ("concept", "edges:\n  - relationship: refines\n    target: concept\n    direction: out\n"),
        ]);
        let authored = authored_relationships(&edge_views(&cs));
        assert_eq!(authored["gage"], BTreeSet::from(["sources-from"]));
        assert_eq!(
            authored["jurisdiction"],
            BTreeSet::from(["appropriated-in"])
        );
        assert!(
            !authored.contains_key("fund"),
            "`in` is authored by the other end"
        );
        assert!(
            !authored.contains_key("concept"),
            "a self-edge authors nothing"
        );

        // `concept` declares only a self-edge; `fund` declares only an inbound one.
        // `jurisdiction` authors, so it is no sink however little it declares itself.
        let sinks = sink_classes(&edge_views(&cs));
        assert_eq!(
            sinks,
            HashSet::from(["concept".to_string(), "fund".to_string()])
        );
    }

    /// A class whose own list is empty is still a sink when another class points at it —
    /// `examples/property`'s `party`. One no declaration mentions has said nothing.
    #[test]
    fn a_class_pointed_at_from_the_other_end_is_a_sink_and_an_unmentioned_one_is_not() {
        let cs = classes(&[
            (
                "instrument",
                "edges:\n  - relationship: grantee\n    target: party\n    direction: out\n",
            ),
            ("party", "edges: []\n"),
            ("note", "label: Note\n"),
        ]);
        assert_eq!(
            sink_classes(&edge_views(&cs)),
            HashSet::from(["party".to_string()])
        );
    }

    /// A declaration with no direction names both ends as authors, so it exempts neither.
    #[test]
    fn a_directionless_declaration_makes_neither_end_a_sink() {
        let cs = classes(&[
            ("a", "edges:\n  - relationship: relates-to\n    target: b\n"),
            ("b", "edges:\n  - relationship: relates-to\n    target: a\n"),
        ]);
        assert!(sink_classes(&edge_views(&cs)).is_empty());
    }

    /// **The stem governs, and it governs against a declared `class:`** rather than only in
    /// its absence.
    ///
    /// Four readers preferred the declared field until #1116 while `class_of`,
    /// `Corpus::defined_classes` and `graph-check` have always read the stem. No corpus on
    /// hand can tell the two apart — the measurement is on [`Class::name`] — so this is the
    /// only place the disagreement is constructed at all, and it is constructed so the rule
    /// has a falsifier rather than only a sentence.
    #[test]
    fn the_file_stem_names_the_class_when_the_declared_field_disagrees() {
        let c = Class::parse(
            ".yidam/corpus/gage.ont.yml",
            "class: measure\nlabel: Gage\n",
        );
        assert_eq!(c.name, "gage");
        // Only the name is the stem's. Everything else is read as the file wrote it.
        assert_eq!(c.label, "Gage");
        // And the contract the public routes publish carries the same name (#1636).
        let contract = c.contract().unwrap();
        assert_eq!(contract.name, "gage");
        assert_eq!(contract.label, "Gage");
    }

    /// A class file that does not parse has no contract, so no route reads it as a class
    /// declaring nothing while `lint` reports it as `malformed-yaml` (#1636).
    #[test]
    fn an_unparseable_class_has_no_contract() {
        for text in [
            "label: \"unclosed\nedges: []\n",
            "- a\n- b\n",
            "just words\n",
        ] {
            let c = Class::parse(".yidam/corpus/reach.ont.yml", text);
            assert!(c.malformed.is_some(), "{text:?} read as well-formed");
            assert!(c.contract().is_err(), "{text:?} has a contract");
        }
        let empty = Class::parse(".yidam/corpus/reach.ont.yml", "");
        assert!(empty.malformed.is_none());
        assert_eq!(empty.contract().unwrap().name, "reach");
    }

    /// The three fields #1116 widened this with, each of which a reader used to reach by
    /// opening the file a second time.
    #[test]
    fn a_class_carries_its_label_and_its_declared_descriptions() {
        let c = Class::parse(
            "gage.ont.yml",
            "class: gage\nlabel: Gage\ndescription: A station.\n\
             properties:\n  - name: datum\n    type: string\n    description: Which datum.\n\
             edges:\n  - relationship: reads\n    target: sensor\n    \
             description: The gage reads a sensor.\n",
        );
        assert_eq!(c.label, "Gage");
        assert_eq!(c.properties[0].description, "Which datum.");
        assert_eq!(c.edges[0].description, "The gage reads a sensor.");
    }

    /// Absent is empty, not unparseable. Every class file written before `label:` and the two
    /// `description:`s were read here still has to load, because this parse is now the only
    /// one and a reader that refused them would take the whole corpus with it.
    #[test]
    fn a_class_declaring_none_of_them_still_parses() {
        let c = Class::parse(
            "gage.ont.yml",
            "class: gage\nproperties:\n  - name: datum\n    type: string\n\
             edges:\n  - relationship: reads\n    target: sensor\n",
        );
        assert!(c.malformed.is_none(), "{:?}", c.malformed);
        assert!(c.label.is_empty());
        assert!(c.properties[0].description.is_empty());
        assert!(c.edges[0].description.is_empty());
    }
}
