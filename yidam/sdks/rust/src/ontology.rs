//! The class contract, read and published.
//!
//! `.yidam/corpus/<class>.ont.yml` declares what an instance of a class carries and what it
//! may link to. `yidam lint` **enforces** that declaration; this module **publishes** it, as
//! JSON Schema that any editor, validator or CI step can apply without linking against
//! yidam at all.
//!
//! # Why the two must not drift
//!
//! A consumer that validates a corpus for itself and a gate that validates the same corpus
//! can disagree in only one direction that matters: the consumer accepting what the gate
//! rejects, silently, until somebody's build fails on a file that looked fine everywhere
//! else. That is the failure RFC-0002 documents at the node-model layer and RFC-0005 at the
//! MCP layer, one level down.
//!
//! So the compiled schema is deliberately **no stricter than the checks**, and each place
//! the two could have come apart is commented where the decision is made:
//!
//! - Declared properties are typed but **not required** — `missing-property` reports and
//!   does not gate, so a schema demanding them would reject instances the gate accepts.
//! - `additionalProperties` on the property bag is closed only when the class declared any
//!   — matching `undeclared-property`, and matching the silence rule below.
//! - Relationships are **not constrained at all**, because whether an edge is licensed
//!   depends on where its target resolves, which JSON Schema cannot see. See
//!   [`compile_class_schema`].
//!
//! # Silence is not a contract
//!
//! A class that declares no `properties:` has said nothing about properties, and the
//! compiled schema constrains none. This rule lives here rather than in each consumer
//! precisely so the three cannot each decide it differently — which is the whole argument
//! for compiling the ontology instead of describing it.

use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

/// One class as the ontology declares it.
///
/// The typed accessor: a consumer reads this rather than reaching into YAML and guessing at
/// field names.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OntologyClass {
    /// The class name: `<class>.ont.yml`'s stem, whatever a `class:` field inside says.
    pub name: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub properties: Vec<OntologyProperty>,
    #[serde(default)]
    pub edges: Vec<OntologyEdge>,
    /// The named aggregates the class declares over its instances (RFC-0071), in the order
    /// written.
    #[serde(default)]
    pub metrics: Vec<OntologyMetric>,
}

/// One named aggregate over a class's instances, as `metrics:` declares it (RFC-0071).
///
/// **Read as written, and judged elsewhere.** The reader keeps every entry that is a mapping
/// with a non-empty `name`, and carries `aggregate`, `over` and `by` through without asking
/// whether the aggregate is one of `count`, `sum`, `avg`, `min`, `max`, whether `over` names
/// a declared `number`, or whether two metrics share a name. Those are `lint`'s findings: a
/// reader that dropped what it could not vouch for would hide the entry from the check that
/// names it, which is the rule `references:` follows one layer over.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OntologyMetric {
    pub name: String,
    /// `count`, `sum`, `avg`, `min` or `max` — as written, or empty when absent.
    #[serde(default)]
    pub aggregate: String,
    /// The property the aggregate is taken over, or empty: a `count` needs none.
    #[serde(default)]
    pub over: String,
    /// The property instances are grouped by, one value of the metric per group, or empty
    /// for one value over the whole class.
    #[serde(default)]
    pub by: String,
    #[serde(default)]
    pub description: String,
}

/// `metrics:` read leniently: anything that is not a list declares none, and an entry is a
/// metric only when it is a mapping with a non-empty `name`. Every other key reads as absent
/// when it is missing or of the wrong shape. Nothing is validated here (RFC-0071).
fn lenient_metrics(value: &crate::yaml::Value) -> Vec<OntologyMetric> {
    let Some(items) = value.as_sequence() else {
        return Vec::new();
    };
    let str_of = |m: &crate::yaml::Mapping, k: &str| {
        m.get(k)
            .and_then(crate::yaml::Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    items
        .iter()
        .filter_map(crate::yaml::Value::as_mapping)
        .map(|m| OntologyMetric {
            name: str_of(m, "name"),
            aggregate: str_of(m, "aggregate"),
            over: str_of(m, "over"),
            by: str_of(m, "by"),
            description: str_of(m, "description"),
        })
        .filter(|m| !m.name.is_empty())
        .collect()
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OntologyProperty {
    pub name: String,
    /// `string`, `text`, `date`, `number`, `ref`, `claim`, `quotation`, `list` — or a type this
    /// corpus coined, which is carried through and left unconstrained.
    #[serde(default, rename = "type")]
    pub property_type: String,
    #[serde(default)]
    pub description: String,
    /// The unit a `number` is written in — `km`, `cfs`, `USD` — or empty for a dimensionless
    /// quantity: a count, an index, a ratio.
    ///
    /// **A unit is a fact about the column, not the cell** (RFC-0040). It is declared once,
    /// here, and instances carry bare numbers, so that an ordering within one property can
    /// never compare across units. The alternatives both put it somewhere an ordering cannot
    /// see: inside the value, where `7 cfs` is text again and cannot be ordered at all, or in
    /// a sibling property, where two instances of one class may carry different units and
    /// `discharge < 100` compares them anyway. Published as `x-yidam-unit` on the compiled
    /// schema, an annotation like `x-yidam-edges`, so an editor can show it and no validator
    /// treats it as a constraint.
    #[serde(default)]
    pub unit: String,
    /// The closed set a `string` may hold — `[extant, demolished, ruin]` — or empty for an
    /// unbounded one.
    ///
    /// **A value set is a fact about the column, declared where the gate can read it**
    /// (RFC-0044). Before this field, a class spelled its set in the description —
    /// `plant | refinery | canal` — which nothing reads, and across seven corpora 40
    /// properties did so while 33 instances held a value outside the set their own class
    /// documented. Declaring the set closes it: `property-type` reports a value outside it,
    /// and the compiled schema carries it as `enum`, a constraint an editor underlines as it
    /// is typed. There is no open marker, because an open list is the description again.
    /// Empty is absent — a closed set of nothing would refuse every value — and the field is
    /// honoured on `string` only; on any other type it is carried and ignored, as `unit` is
    /// off `number`.
    #[serde(default)]
    pub values: Vec<String>,
    /// Whether every instance of the class must carry this property.
    ///
    /// **Absent means false**, and not out of timidity: every corpus written before this
    /// field existed was written under a schema where the question could not be asked.
    /// Defaulting to `true` would require a declaration nobody made, in every derived
    /// repository at once — a gate arriving in a corpus that never agreed to it.
    ///
    /// It is what lets `missing-property` gate at all. Without it the check cannot tell
    /// *every instance of this class has this* from *an instance may have this*, and gating
    /// on the second reading asserts a contract the ontology never wrote.
    #[serde(default)]
    pub required: bool,
    /// The scalar type every item of a `list` has — `string`, `date`, `claim` — or empty.
    ///
    /// **A list declares what its items are in one of two ways, or not at all** (RFC-0050):
    /// `items:` names one scalar type, and [`Self::fields`] declares a record. `values:` and
    /// `unit:` on the list apply to each item. Carried and ignored off `list`.
    #[serde(default)]
    pub items: String,
    /// The fields of the record every item of a `list` is, or empty.
    ///
    /// Declared in the grammar a class's own properties use, and closed the way a class's
    /// property bag is: a key no field names is reported, once any field is named. A `claim`
    /// field is the standing of the entry, not of the node that holds it.
    ///
    /// **Read leniently, one field at a time.** Deserialising this with the derive would let
    /// one wrongly shaped field empty the whole class, where the Python and TypeScript
    /// readers keep every mapping and blank the key they cannot read; a parity fixture holds
    /// all three to the second.
    #[serde(default, deserialize_with = "lenient_fields")]
    pub fields: Vec<OntologyProperty>,
}

/// `fields:` as the other two SDKs read it: every mapping is a field, a key of the wrong
/// shape reads as absent, and anything that is not a list declares none.
fn lenient_fields<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> Result<Vec<OntologyProperty>, D::Error> {
    let value = <crate::yaml::Value as serde::Deserialize>::deserialize(d)?;
    Ok(lenient_properties(&value))
}

fn lenient_properties(value: &crate::yaml::Value) -> Vec<OntologyProperty> {
    let Some(items) = value.as_sequence() else {
        return Vec::new();
    };
    let str_of = |m: &crate::yaml::Mapping, k: &str| {
        m.get(k)
            .and_then(crate::yaml::Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    items
        .iter()
        .filter_map(crate::yaml::Value::as_mapping)
        .map(|m| OntologyProperty {
            name: str_of(m, "name"),
            property_type: str_of(m, "type"),
            description: str_of(m, "description"),
            unit: str_of(m, "unit"),
            values: m
                .get("values")
                .and_then(crate::yaml::Value::as_sequence)
                .map(|v| {
                    v.iter()
                        .filter_map(|i| i.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
            required: m.get("required").and_then(crate::yaml::Value::as_bool) == Some(true),
            items: str_of(m, "items"),
            fields: m.get("fields").map(lenient_properties).unwrap_or_default(),
        })
        .collect()
}

/// The types an `items:` may name, and a record field may have (RFC-0050).
///
/// Everything a value can be on its own. `list` is out because no corpus nests one, and
/// `quotation` because it already takes a list of itself — and, as a field, because the
/// quotation reader matches only top-level keys, so a nested one would go unchecked.
pub const LIST_ITEM_TYPES: [&str; 6] = ["string", "text", "ref", "date", "number", "claim"];

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct OntologyEdge {
    pub relationship: String,
    #[serde(default)]
    pub target: String,
    /// `out` when instances of this class author the link, `in` when the other side does.
    #[serde(default)]
    pub direction: String,
    #[serde(default)]
    pub description: String,
    /// How many instances of the target one instance of this class links to — `one`,
    /// `zero-or-one`, `one-or-more` or `many` — as written, or empty when the edge does not
    /// say (RFC-0072). Read and published; whether the word is one of the four is `lint`'s.
    #[serde(default)]
    pub cardinality: String,
    /// Whether following this relationship is declared never to come back to the node it
    /// left (RFC-0089). `true` when the edge writes `acyclic: true` or names an acyclic
    /// group; `false`, absent and any other value all read as not declared.
    #[serde(default)]
    pub acyclic: bool,
    /// The acyclic group the edge names, as `acyclic: <group>` writes it, or empty when it
    /// writes `true` or declares nothing (RFC-0089, amended by #2382). Every relationship
    /// naming one group is walked as one order; `true` is a group of one.
    /// [`is_acyclic_group`] says which strings name one.
    #[serde(default)]
    pub acyclic_group: String,
}

/// Whether `acyclic:` written as this string names an acyclic group (RFC-0089, amended by
/// #2382): a slug, as [`crate::uri::is_slug`] reads one, other than a word some YAML reader
/// takes for a boolean.
///
/// A quoted `"true"` is a boolean written as a string, a slip rather than a group, so it reads
/// as absent as it always has. So do `y`, `n`, `yes`, `no`, `on` and `off`: YAML 1.1, which
/// the Python SDK's reader speaks, reads them as booleans, so `acyclic: no` would otherwise
/// declare a group here and nothing there. An empty string, or one with a space or a capital,
/// reads as absent too: the editor schema underlines each where it is written.
pub fn is_acyclic_group(s: &str) -> bool {
    crate::uri::is_slug(s) && !NOT_GROUP_NAMES.contains(&s)
}

/// The slugs `acyclic:` never reads as a group name: the words a YAML reader may take for a
/// boolean (#2382).
const NOT_GROUP_NAMES: [&str; 8] = ["true", "false", "y", "n", "yes", "no", "on", "off"];

/// Classes the ontology says nothing points at.
///
/// The same derivation `orphan-in` exempts on, exposed here so a consumer computing a
/// per-class orphan expectation reads the rule rather than re-deriving it.
///
/// **It takes the whole ontology, and that is the correction.** This was once
/// `OntologyClass::is_source_class(&self)`, reading one class's own edge list for a
/// `direction: in` entry — which reads half the ontology. `B: {target: A, direction: out}`
/// declares that instances of `B` point at instances of `A`; it is the same fact as
/// `A: {direction: in}`, stated from the authoring end, and `target` is *"the class at the
/// other end, whichever end authors the link"*. Reading only a class's own list treated its
/// silence about inbound edges as a positive declaration that nothing points at it. Measured
/// upstream: all three classes of the worked example derived as source classes, so
/// `orphan-in` could not fire anywhere in it.
///
/// Two things it deliberately does not do:
///
/// - **A class declaring no edges at all is not a source class.** It has said nothing about
///   its shape, and reading silence as a declaration would exempt every instance in a corpus
///   whose ontology is not filled in.
/// - **A self-edge does not make a class pointed at.** `reach -downstream-of-> reach` says
///   instances relate to each other, not that every instance is cited — any acyclic
///   self-relation has an endpoint that is not.
pub fn source_classes(classes: &[OntologyClass]) -> BTreeSet<String> {
    let mut pointed: BTreeSet<&str> = BTreeSet::new();
    for c in classes {
        for e in c.edges.iter().filter(|e| e.target != c.name) {
            match e.direction.as_str() {
                "in" => {
                    pointed.insert(c.name.as_str());
                }
                "out" => {
                    pointed.insert(e.target.as_str());
                }
                // A declaration that does not say which way it runs exempts neither end.
                _ => {
                    pointed.insert(c.name.as_str());
                    pointed.insert(e.target.as_str());
                }
            }
        }
    }
    classes
        .iter()
        .filter(|c| !c.edges.is_empty() && !pointed.contains(c.name.as_str()))
        .map(|c| c.name.clone())
        .collect()
}

/// The evidence tokens a `claim` property may hold, in both spellings.
///
/// Bare is what a typed vocabulary stores; bracketed is what a corpus writes after being
/// told the prose scan needs brackets. Both are accepted by the counter, so both are
/// accepted here — a schema that took only one would reject corpora the gate counts.
pub const CLAIM_TOKENS: [&str; 6] = [
    "verified",
    "inference",
    "open",
    "[verified]",
    "[inference]",
    "[open]",
];

/// Why a class definition could not be read: the document is not YAML, or it is YAML whose
/// top level is not a mapping.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClassParseError {
    reason: String,
}

impl ClassParseError {
    /// What the YAML reader said, or that the top level was not a mapping.
    pub fn reason(&self) -> &str {
        &self.reason
    }
}

impl std::fmt::Display for ClassParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.reason)
    }
}

impl std::error::Error for ClassParseError {}

/// Read a class definition. `name` is the class: the `<class>.ont.yml` file stem.
///
/// **The stem names the class, and a `class:` field inside does not** (#1636). An instance
/// lives in `corpus/<stem>/` and `lint` resolves its class by that directory, so a file
/// `thread.ont.yml` declaring `class: strand` is the class `thread`. This function used to
/// prefer the field, and the CLI kept a second parser that did not, so one file was two
/// classes depending on which command read it.
///
/// **A document that does not parse is an error, not a class that declares nothing.** An
/// empty class constrains nothing under the silence rule, which made an unreadable file
/// indistinguishable from one nobody had filled in: its compiled schema accepted anything
/// and its edges read as unstated. An empty document is not an error: it has declared
/// nothing, and says so.
///
/// Every key is read leniently, as `fields:` is: a value of the wrong shape reads as absent
/// and an entry that is not a mapping is no property or edge, so one wrongly shaped key never
/// costs the class its other declarations. The Python and TypeScript readers do the same,
/// and the parity fixtures hold all three to it.
pub fn parse_class(name: &str, content: &str) -> Result<OntologyClass, ClassParseError> {
    let doc: crate::yaml::Value = crate::yaml::from_str(content).map_err(|e| ClassParseError {
        reason: e.to_string(),
    })?;
    let empty = crate::yaml::Mapping::new();
    let map = match &doc {
        crate::yaml::Value::Null => &empty,
        crate::yaml::Value::Mapping(m) => m,
        _ => {
            return Err(ClassParseError {
                reason: "a class definition is a mapping, and this document is not one".into(),
            })
        }
    };
    let str_of = |m: &crate::yaml::Mapping, k: &str| {
        m.get(k)
            .and_then(crate::yaml::Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let group_of = |m: &crate::yaml::Mapping| {
        m.get("acyclic")
            .and_then(crate::yaml::Value::as_str)
            .filter(|s| is_acyclic_group(s))
            .unwrap_or_default()
            .to_string()
    };
    let edges = map
        .get("edges")
        .and_then(crate::yaml::Value::as_sequence)
        .map(|items| {
            items
                .iter()
                .filter_map(crate::yaml::Value::as_mapping)
                .map(|e| OntologyEdge {
                    relationship: str_of(e, "relationship"),
                    target: str_of(e, "target"),
                    direction: str_of(e, "direction"),
                    description: str_of(e, "description"),
                    cardinality: str_of(e, "cardinality"),
                    acyclic: e.get("acyclic").and_then(crate::yaml::Value::as_bool) == Some(true)
                        || !group_of(e).is_empty(),
                    acyclic_group: group_of(e),
                })
                .collect()
        })
        .unwrap_or_default();
    Ok(OntologyClass {
        name: name.to_string(),
        label: str_of(map, "label"),
        description: str_of(map, "description"),
        properties: map
            .get("properties")
            .map(lenient_properties)
            .unwrap_or_default(),
        edges,
        metrics: map.get("metrics").map(lenient_metrics).unwrap_or_default(),
    })
}

/// The JSON Schema a declared property's value must satisfy.
///
/// Mirrors `lint`'s `property-type` check exactly, including what it declines to check: a
/// type the corpus coined for itself compiles to `true` — valid against anything — because
/// a schema that rejected every type it had not heard of would make coining one impossible.
///
/// A `string` declaring `values:` compiles to that set as `enum` (RFC-0044): a constraint
/// and not an annotation, because the gate refuses a value outside it, and a schema that
/// admitted one would be looser than the check it exists to be no stricter than. The set is
/// written as declared — no sorting, no trimming — so the three compilers cannot come apart
/// on a normalisation none of them was asked for.
fn property_schema(property: &OntologyProperty) -> Value {
    if property.property_type == "list" {
        return list_schema(property);
    }
    scalar_schema(&property.property_type, &property.values)
}

/// A declared property's schema with its `description` and `unit` riding along as
/// annotations, as a class's own properties and a record's fields both carry them.
fn annotated_schema(property: &OntologyProperty) -> Value {
    let mut schema = property_schema(property);
    if let Value::Object(map) = &mut schema {
        if !property.description.is_empty() {
            map.insert("description".into(), json!(property.description));
        }
        if !property.unit.is_empty() {
            map.insert("x-yidam-unit".into(), json!(property.unit));
        }
    }
    schema
}

/// A `list` (RFC-0050): a non-empty array, of one scalar type or of one closed record.
///
/// A declaration the gate reports — `items:` and `fields:` together, or either naming a
/// type outside [`LIST_ITEM_TYPES`] — compiles to `true`, because the gate constrains
/// nothing under a declaration it refused, and a schema that did would be stricter than it.
/// A bare `list` checks only the array, which is what the one corpus that coined the type
/// before it existed relies on.
fn list_schema(property: &OntologyProperty) -> Value {
    let item_type = |t: &str| LIST_ITEM_TYPES.contains(&t);
    let items = match (property.items.as_str(), property.fields.as_slice()) {
        ("", []) => None,
        (t, []) if item_type(t) => Some(match t {
            // One tag per item: the one-or-a-list tolerance is the property's, not an item's.
            "claim" => json!({ "enum": CLAIM_TOKENS }),
            t => scalar_schema(t, &property.values),
        }),
        ("", fields) if !fields.iter().any(reported_field) => {
            let mut declared = Map::new();
            for f in fields {
                declared.insert(f.name.clone(), annotated_schema(f));
            }
            let mut record = Map::new();
            record.insert("type".into(), json!("object"));
            record.insert("properties".into(), Value::Object(declared));
            let required: Vec<Value> = fields
                .iter()
                .filter(|f| f.required)
                .map(|f| json!(f.name))
                .collect();
            if !required.is_empty() {
                record.insert("required".into(), Value::Array(required));
            }
            // Closed, as the class's own bag is: `property-type` reports a key no field names.
            record.insert("additionalProperties".into(), json!(false));
            Some(Value::Object(record))
        }
        _ => return Value::Bool(true),
    };
    let mut schema = Map::new();
    schema.insert("type".into(), json!("array"));
    schema.insert("minItems".into(), json!(1));
    if let Some(items) = items {
        schema.insert("items".into(), items);
    }
    Value::Object(schema)
}

/// Whether the gate refuses a field's type: `list` and `quotation` are named and refused.
/// A type the corpus coined is carried, as it is at class level, and compiles to `true`.
fn reported_field(field: &OntologyProperty) -> bool {
    matches!(field.property_type.as_str(), "list" | "quotation")
}

fn scalar_schema(property_type: &str, values: &[String]) -> Value {
    match property_type {
        "string" if !values.is_empty() => {
            json!({ "type": "string", "minLength": 1, "enum": values })
        }
        "string" | "text" | "ref" => json!({ "type": "string", "minLength": 1 }),
        // Structural, not a calendar: `2024-02-31` satisfies this and is somebody else's
        // finding. What it catches is a date field carrying prose — and **at whatever
        // precision the corpus knows**, because `1985` is not prose. The three arms match
        // `property-type`'s predicate exactly; a schema stricter than the gate underlines,
        // in the editor, a value the build accepts.
        "date" => json!({ "type": "string", "pattern": "^[0-9]{4}(-[0-9]{2}(-[0-9]{2})?)?$" }),
        // A YAML number, unquoted. `"7"` is text and the gate says so — the mirror of the
        // date arm's advice to quote `00060`. One arm and not `integer` beside it: the
        // ordering is the same, the gate is the same, and across 2,762 measured nodes no
        // corpus coined either, so a split would be deciding by taste (RFC-0040).
        "number" => json!({ "type": "number" }),
        // A list is legal here and nowhere else: the counter reads a list of tags as one
        // claim each, so a corpus writing `claim_tag: [open]` unquoted has written a
        // one-element list without meaning to.
        "claim" => json!({
            "anyOf": [
                { "enum": CLAIM_TOKENS },
                { "type": "array", "items": { "enum": CLAIM_TOKENS } }
            ]
        }),
        // A span and the catalog entry it is quoted from, one or a non-empty list of them
        // (RFC-0046). Only the shape: whether the words are in the bytes needs the vault
        // cache, which no schema can reach. No fourth key, because the gate refuses one.
        "quotation" => {
            let one = json!({
                "type": "object",
                "properties": {
                    "of": { "type": "string", "minLength": 1 },
                    "span": { "type": "string", "minLength": 1 },
                    "sha256": { "type": "string", "pattern": "^[0-9a-f]{64}$" }
                },
                "required": ["of", "span"],
                "additionalProperties": false
            });
            json!({ "anyOf": [one, { "type": "array", "minItems": 1, "items": one }] })
        }
        _ => Value::Bool(true),
    }
}

/// Compile a class definition into a JSON Schema for its instances.
///
/// # What it constrains, and what it does not
///
/// **`required` is emitted for exactly the properties declared `required: true`** (#301).
/// The compiled schema must be no stricter than the gate: before the declaration existed
/// this list was always empty, because `missing-property` could only warn — it could not
/// tell *every instance carries this* from *an instance may* — and a schema demanding a
/// declared property would have rejected instances the gate accepts. The declaration now
/// answers that question once, and `missing-property` gates on the same answer, so the two
/// move together rather than one outrunning the other.
///
/// An empty list is omitted rather than written as `required: []`: that would be a
/// different document for the same meaning, and these schemas are compared byte for byte
/// against the Python and TypeScript compilers.
///
/// **`links[].relationship` is left open.** The gate licenses a relationship only for edges
/// that land on another *instance*: a link to `../<class>.ont.yml` or into the catalog is a
/// citation, and no class declares those. JSON Schema cannot resolve a path, so a schema
/// restricting `relationship` to the declared list would reject the `instance-of` link
/// every instance is required to carry. The declared relationships are published as an
/// annotation instead, under `x-yidam-edges`, where a consumer can offer completion from
/// them without any validator treating them as a constraint.
pub fn compile_class_schema(class: &OntologyClass) -> Value {
    let mut root = Map::new();
    root.insert(
        "$schema".into(),
        json!("https://json-schema.org/draft/2020-12/schema"),
    );
    root.insert(
        "title".into(),
        json!(format!("yidam corpus node — {}", class.name)),
    );
    if !class.description.is_empty() {
        root.insert("description".into(), json!(class.description));
    }
    root.insert("type".into(), json!("object"));

    let mut properties = Map::new();
    // The one thing a per-class schema can say that the shared node schema cannot: which
    // class this file is an instance of. A node filed under the wrong directory is caught
    // by `unknown-class`; this catches the same thing while typing.
    properties.insert("class".into(), json!({ "const": class.name }));

    // Silence is not a contract. A class declaring no properties constrains none — and in
    // particular does not close `additionalProperties`, which would reject every instance
    // in a corpus whose ontology is not filled in.
    if !class.properties.is_empty() {
        let mut declared = Map::new();
        for p in &class.properties {
            declared.insert(p.name.clone(), annotated_schema(p));
        }
        let mut bag = Map::new();
        bag.insert("type".into(), json!("object"));
        bag.insert("properties".into(), Value::Object(declared));
        // **Emitted for exactly the properties declared `required: true`.** The compiled
        // schema must be no stricter than the gate: before the declaration existed this
        // list was always empty, because `missing-property` could only warn and a schema
        // that required a declared property would have underlined, in the editor, an
        // omission the gate accepts. Now the two move together — the same declaration
        // decides both, so neither can outrun the other.
        let required: Vec<Value> = class
            .properties
            .iter()
            .filter(|p| p.required)
            .map(|p| json!(p.name))
            .collect();
        if !required.is_empty() {
            bag.insert("required".into(), Value::Array(required));
        }
        // Closed, matching `undeclared-property`, which gates.
        bag.insert("additionalProperties".into(), json!(false));
        properties.insert("properties".into(), Value::Object(bag));
    }

    root.insert("properties".into(), Value::Object(properties));
    root.insert("required".into(), json!(["class"]));
    // Permissive at the top level, as the shared node schema is and for the reason measured
    // there: derived corpora carry their own fields, and closing this rejected 117 nodes of
    // 117 in one repository.
    root.insert("additionalProperties".into(), json!(true));

    if !class.edges.is_empty() {
        root.insert(
            "x-yidam-edges".into(),
            Value::Array(
                class
                    .edges
                    .iter()
                    .map(|e| {
                        let mut edge = Map::new();
                        edge.insert("relationship".into(), json!(e.relationship));
                        edge.insert("target".into(), json!(e.target));
                        edge.insert("direction".into(), json!(e.direction));
                        // Only when declared, so a class written before RFC-0072 compiles to
                        // the document it always did.
                        if !e.cardinality.is_empty() {
                            edge.insert("cardinality".into(), json!(e.cardinality));
                        }
                        // The same for a declared loop-free relationship (RFC-0089 §2): the
                        // group it names, or `true` when it names none (#2382).
                        if !e.acyclic_group.is_empty() {
                            edge.insert("acyclic".into(), json!(e.acyclic_group));
                        } else if e.acyclic {
                            edge.insert("acyclic".into(), json!(true));
                        }
                        Value::Object(edge)
                    })
                    .collect(),
            ),
        );
    }

    // The declared metrics, published the way the edges are: an annotation a consumer can
    // read and no validator treats as a constraint, because a metric is a question asked of
    // the class's instances together and says nothing about any one of them (RFC-0071). A key
    // the metric does not declare is omitted rather than written empty, and the whole array
    // is omitted when the class keeps no metric, so a class written before the field compiles
    // byte for byte as it did.
    if !class.metrics.is_empty() {
        root.insert(
            "x-yidam-metrics".into(),
            Value::Array(
                class
                    .metrics
                    .iter()
                    .map(|m| {
                        let mut metric = Map::new();
                        metric.insert("name".into(), json!(m.name));
                        for (key, value) in [
                            ("aggregate", &m.aggregate),
                            ("over", &m.over),
                            ("by", &m.by),
                        ] {
                            if !value.is_empty() {
                                metric.insert(key.into(), json!(value));
                            }
                        }
                        Value::Object(metric)
                    })
                    .collect(),
            ),
        );
    }

    Value::Object(root)
}

#[cfg(test)]
mod source_class_tests {
    use super::*;

    fn class(name: &str, edges: &[(&str, &str)]) -> OntologyClass {
        OntologyClass {
            name: name.into(),
            edges: edges
                .iter()
                .map(|(target, direction)| OntologyEdge {
                    relationship: "r".into(),
                    target: (*target).into(),
                    direction: (*direction).into(),
                    description: String::new(),
                    cardinality: String::new(),
                    acyclic: false,
                    acyclic_group: String::new(),
                })
                .collect(),
            ..Default::default()
        }
    }

    /// The correction: an inbound relationship declared from the authoring end.
    #[test]
    fn a_class_another_class_points_at_is_not_a_source_class() {
        let classes = [
            class("gage", &[("concept", "out")]),
            class("concept", &[("concept", "out")]),
        ];
        let sources = source_classes(&classes);
        assert!(!sources.contains("concept"));
        assert!(sources.contains("gage"));
    }

    /// A self-relation has endpoints, so it cannot mean every instance is cited.
    #[test]
    fn a_self_edge_does_not_make_a_class_pointed_at() {
        assert!(source_classes(&[class("reach", &[("reach", "out")])]).contains("reach"));
    }

    /// Silence is not a declaration.
    #[test]
    fn a_class_declaring_no_edges_is_not_a_source_class() {
        assert!(source_classes(&[class("quiet", &[])]).is_empty());
    }

    /// An ambiguous declaration exempts neither end.
    #[test]
    fn a_directionless_declaration_exempts_neither_end() {
        let classes = [class("a", &[("b", "")]), class("b", &[("c", "out")])];
        assert!(source_classes(&classes).is_empty());
    }
}

#[cfg(test)]
mod parse_class_tests {
    use super::*;

    /// The stem governs against a declared `class:`, not only in its absence (#1636).
    #[test]
    fn the_stem_names_the_class_when_the_field_disagrees() {
        let class = parse_class("thread", "class: strand\nlabel: Thread\n").unwrap();
        assert_eq!(class.name, "thread");
        assert_eq!(class.label, "Thread");
    }

    /// Not YAML, or YAML whose top level is not a mapping, is refused rather than read as a
    /// class that declares nothing.
    #[test]
    fn a_document_that_does_not_parse_is_an_error() {
        assert!(parse_class("thread", "label: \"unclosed\nedges: []\n").is_err());
        assert!(parse_class("thread", "- a\n- b\n").is_err());
        assert!(parse_class("thread", "just words\n").is_err());
    }

    /// An empty document has declared nothing, which is not the same as being unreadable.
    #[test]
    fn an_empty_document_is_a_class_declaring_nothing() {
        for content in ["", "# a comment\n", "~\n"] {
            let class = parse_class("thread", content).unwrap();
            assert_eq!(class.name, "thread");
            assert!(class.properties.is_empty() && class.edges.is_empty());
        }
    }

    /// One wrongly shaped key costs the class that key, and nothing else.
    #[test]
    fn a_wrongly_shaped_key_reads_as_absent() {
        let class = parse_class(
            "thread",
            "label: 7\nproperties:\n  - name: gauge\n    type: [number]\n    required: \"yes\"\n  \
             - loose\n  - name: colour\n    type: string\nedges:\n  - relationship: ties\n    \
             target: knot\n    direction: ~\n",
        )
        .unwrap();
        assert_eq!(class.label, "");
        let names: Vec<&str> = class.properties.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["gauge", "colour"]);
        assert_eq!(class.properties[0].property_type, "");
        assert!(!class.properties[0].required);
        assert_eq!(class.edges[0].target, "knot");
        assert_eq!(class.edges[0].direction, "");
    }

    /// A metric is kept as written: no aggregate vocabulary, no check that `over` is declared.
    #[test]
    fn a_metric_is_read_as_written() {
        let class = parse_class(
            "transfer",
            "metrics:\n  - name: total_amount\n    aggregate: sum\n    over: amount\n    \
             by: currency\n    description: One total per currency.\n  - name: tally\n    \
             aggregate: median\n    over: nowhere\n",
        )
        .unwrap();
        assert_eq!(
            class.metrics,
            [
                OntologyMetric {
                    name: "total_amount".into(),
                    aggregate: "sum".into(),
                    over: "amount".into(),
                    by: "currency".into(),
                    description: "One total per currency.".into(),
                },
                OntologyMetric {
                    name: "tally".into(),
                    aggregate: "median".into(),
                    over: "nowhere".into(),
                    ..Default::default()
                },
            ]
        );
    }

    /// An entry that is not a mapping, or has no usable name, is no metric; its neighbours,
    /// and the class's properties and edges, are kept.
    #[test]
    fn a_malformed_metric_costs_only_itself() {
        let class = parse_class(
            "transfer",
            "properties:\n  - name: amount\n    type: number\nedges:\n  - relationship: from\n    \
             target: account\nmetrics:\n  - contributions\n  - aggregate: count\n  - name: 7\n  \
             - name: \"\"\n  - name: n\n    aggregate: [count]\n    over: {a: b}\n",
        )
        .unwrap();
        assert_eq!(class.properties.len(), 1);
        assert_eq!(class.edges.len(), 1);
        assert_eq!(
            class.metrics,
            [OntologyMetric {
                name: "n".into(),
                ..Default::default()
            }]
        );
        for content in ["metrics: count\n", "metrics: {name: n}\n", "metrics: ~\n"] {
            assert!(parse_class("transfer", content).unwrap().metrics.is_empty());
        }
    }

    /// A cardinality is a string as written, or absent.
    #[test]
    fn an_edge_cardinality_is_a_string_or_absent() {
        let class = parse_class(
            "parameter",
            "edges:\n  - relationship: parameter-of\n    target: model\n    cardinality: one\n  \
             - relationship: cites\n    target: source\n    cardinality: [one, many]\n  \
             - relationship: notes\n    target: memo\n",
        )
        .unwrap();
        let cards: Vec<&str> = class.edges.iter().map(|e| e.cardinality.as_str()).collect();
        assert_eq!(cards, ["one", "", ""]);
    }

    /// `acyclic` is declared only by `true` here: `false`, a quoted `"true"` and absence are not.
    #[test]
    fn an_edge_is_acyclic_only_when_it_says_true() {
        let class = parse_class(
            "unit",
            "edges:\n  - relationship: requires\n    target: unit\n    acyclic: true\n  \
             - relationship: part-of\n    target: course\n    acyclic: false\n  \
             - relationship: amends\n    target: unit\n    acyclic: \"true\"\n  \
             - relationship: notes\n    target: memo\n",
        )
        .unwrap();
        let declared: Vec<bool> = class.edges.iter().map(|e| e.acyclic).collect();
        assert_eq!(declared, [true, false, false, false]);
    }

    /// A slug names an acyclic group and declares the edge; `true` names none. An empty
    /// string, a quoted boolean and a phrase are not names, and declare nothing (#2382).
    #[test]
    fn an_edge_names_an_acyclic_group_with_a_slug() {
        let class = parse_class(
            "unit",
            "edges:\n  - relationship: requires\n    target: unit\n    acyclic: prerequisite\n  \
             - relationship: builds-on\n    target: unit\n    acyclic: true\n  \
             - relationship: amends\n    target: unit\n    acyclic: \"\"\n  \
             - relationship: cites\n    target: unit\n    acyclic: \"false\"\n  \
             - relationship: notes\n    target: unit\n    acyclic: Prerequisite Order\n",
        )
        .unwrap();
        let read: Vec<(bool, &str)> = class
            .edges
            .iter()
            .map(|e| (e.acyclic, e.acyclic_group.as_str()))
            .collect();
        assert_eq!(
            read,
            [
                (true, "prerequisite"),
                (true, ""),
                (false, ""),
                (false, ""),
                (false, "")
            ]
        );
        assert!(is_acyclic_group("prerequisite-order"));
        for s in ["", "true", "false", "Order", "an order", "-order"] {
            assert!(!is_acyclic_group(s), "{s:?}");
        }
    }

    /// A word YAML 1.1 reads as a boolean is no group name: `acyclic: no` must not declare a
    /// group where the Python reader sees `false` (#2382).
    #[test]
    fn a_yaml_boolean_word_names_no_acyclic_group() {
        for s in ["y", "n", "yes", "no", "on", "off"] {
            assert!(!is_acyclic_group(s), "{s:?}");
        }
        let class = parse_class(
            "unit",
            "edges:\n  - relationship: requires\n    target: unit\n    acyclic: no\n  \
             - relationship: amends\n    target: unit\n    acyclic: off\n  \
             - relationship: cites\n    target: unit\n    acyclic: yes\n",
        )
        .unwrap();
        assert!(class
            .edges
            .iter()
            .all(|e| !e.acyclic && e.acyclic_group.is_empty()));
    }
}
