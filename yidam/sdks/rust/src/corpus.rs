//! The corpus node, as it is written on disk.
//!
//! # One model, and the one that ships
//!
//! This module used to hold a Markdown parser — `parse_node`, `extract_claims`,
//! `extract_links`: H1 title, kind derived from the path prefix, one claim per line, links
//! read out of `[label](target)`. Three SDKs agreed about it exactly, for seven minor
//! versions of the parity surface, and **no product ever called any of it**. RFC-0002 named
//! that split and RFC-0013 closed it in favour of the YAML instance; neither function the
//! close specified was ever written, and both documents were recorded `Implemented` anyway.
//!
//! A node is a YAML document. That is what the CLI walks, what the reports count, what the
//! editor declines to reimplement, and what every derived corpus commits — measured over
//! eighteen of them (#713): 2,762 instance nodes, and **not one Markdown node**. Every `.md`
//! under `.yidam/corpus/` is a class `README.md` or `ACTIONS.md`, which is guidance and not a
//! node. So there is no `project_markdown` here either: an ingestion path for an authoring
//! style no corpus uses would be this module's own mistake, one function later.
//!
//! # Unknown keys are kept, and that reverses RFC-0013
//!
//! RFC-0013 §"`properties:` surfaced, typed, deny-unknown" specified that this parser set
//! `deny_unknown_fields`, so an unspecced key is an error rather than a silent drop. That is
//! wrong on evidence gathered since, and it is reversed here rather than carried forward.
//!
//! Closing the node shape rejects **117 nodes of 117** in one derived repository — which
//! writes `summary`, `findings`, `revisions` and `unfilled` at the top level — and did the
//! same to a projecting consumer. Worse than rejection is what serde does without it: those
//! keys are *dropped*, so a checker reading the parsed node measures a fraction of what the
//! node says. On one corpus that is 118 lines against 21 (#674), and across the population
//! the gap is 21.8% of a node's bytes against 50.5% (#713).
//!
//! So [`CorpusInstance::extra`] keeps every top-level key this struct does not name. Which of
//! them carry prose is declared per class in the ontology, not decided here.
//!
//! # A YAML date is a string, spelled as written
//!
//! This is the divergence the surface exists to catch, and it is not hypothetical: 41% of the
//! nodes in the measured population carry a date. Given `occurred: 1886-07-04`:
//!
//! | | reads it as |
//! |---|---|
//! | Rust, `serde-saphyr` (YAML 1.2 core schema) | `"1886-07-04"` |
//! | TypeScript, `yaml` (YAML 1.2 core schema) | `"1886-07-04"` |
//! | Python, `pyyaml` (YAML 1.1) | `datetime.date(1886, 7, 4)` — which `json.dumps` refuses |
//!
//! Two of three agree by accident of which YAML version their library implements. The
//! contract is the majority reading **and the one the corpus means**: a timestamp is a
//! scalar string carrying its source text, because every consumer of these values reads them
//! as text. The Python SDK strips the timestamp resolver to get there; the fixture
//! `unquoted-dates-stay-text.toml` is what fails when it is put back.

use serde::{Deserialize, Serialize};

/// One relationship, as the instance wrote it.
///
/// `claim_tag` and `source` say what the edge rests on. An edge is a claim written as structure
/// (`guidelines/agent-conduct.md`), and until #587 the graph a calculator actually walks held
/// the only claims exempt from the corpus's own evidence discipline: the two keys were on a
/// large share of the edges in every corpus measured and were being dropped on the floor by a
/// struct that named neither.
///
/// **This parser still does not interpret them**, and that is the division of labour rather
/// than a gap. `edge-untagged` and `edge-verified-unsourced` grade the values, through
/// `claims::parse_tag` — the same reader that grades a node's `type: claim` property, so an
/// edge's standing is not a second opinion about what the vocabulary admits.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CorpusLink {
    pub target: Option<String>,
    pub relationship: Option<String>,
    /// A standing, or a list of them — the class schema admits both spellings, so this is
    /// held untyped rather than guessing which a corpus meant.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub claim_tag: Option<crate::yaml::Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
}

/// One claim resting on a node in an installed dependency (RFC-0019).
///
/// Beside `links:` and never inside it: a foreign node may be read and may not be an edge
/// target, so a citation is a different object from a relationship.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ExternalCitation {
    pub package: Option<String>,
    pub node: Option<String>,
    pub commit: Option<String>,
    pub tag: Option<String>,
    pub span: Option<String>,
}

/// One refusal a node declares in its own prose (RFC-0045).
///
/// A refusal is a sentence saying what the node's author declines to conclude — *"It does not
/// establish that the decline has ended."* It is declared because it cannot be detected: the
/// best lexicon measured against human rulings found 12 of 33, and the widest flagged 22
/// paragraphs that were not refusals. `span` quotes the sentence verbatim from the node's own
/// prose, for the reason a citation quotes one: a sentence number rots invisibly when the prose
/// is rewritten, and a quote is held to the text by `refusal-span-drift`.
///
/// **A field, not a fourth tag.** A refusal is not a standing, and the sentence that makes one
/// usually carries a tag of its own. The two are independent, so they are held apart.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Refusal {
    pub span: Option<String>,
    /// What the sentence declines to conclude, in a few words. Optional and never read by a
    /// check: it is for the reader of an artifact that has to answer the refusal.
    pub inference: Option<String>,
}

/// A paragraph of the node's prose that a person ruled is not a refusal (RFC-0057).
///
/// The other direction of a ruling. A proposer flags a paragraph by its shape, a hedge beside
/// a negation, and about four in ten of the paragraphs it flags decline nothing. Without a
/// place to say so, every run flags the same paragraphs again. `span` quotes the node's own
/// prose, as a [`Refusal`]'s does, and `refusal-span-drift` holds it to the text.
///
/// **Its own list, not a flag on [`Refusal`].** A `refuses:` entry is one an artifact citing
/// the node must answer. A ruled non-refusal is the opposite, and a reader that wants one
/// list should not have to filter the other out of it.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct NotRefusal {
    pub span: Option<String>,
}

/// Read leniently, as the Python and TypeScript readers read it: an entry that is not a mapping,
/// or a `span` that is not a string, is an entry with no span. A derived reader refused the
/// whole node over one stray `- some text`, so the node came back empty here while the other
/// two kept every field it held. `refusal-span-drift` reports the spanless entry instead.
impl<'de> Deserialize<'de> for NotRefusal {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let entry = crate::yaml::Value::deserialize(d)?;
        let span = entry
            .get("span")
            .and_then(crate::yaml::Value::as_str)
            .map(str::to_string);
        Ok(Self { span })
    }
}

/// A relationship the node's class authors that this node leaves unwritten on purpose (#2052).
///
/// `relationship` names the edge, and `span` quotes the sentence of the node's own prose that
/// says why it is not there. A class's `edges:` are per class and the reason an edge would be
/// false is per instance: the officer of a district larger than the county, whose residence the
/// corpus declined to research, is a `person` beside persons who do reside in it.
///
/// **The span is the price of the declaration.** `only-instance-of` honours an entry only while
/// its span is in the prose, so an entry that argues nothing silences nothing, and a stub or a
/// bulk import, which declare nothing, are reported as before.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Withheld {
    pub relationship: Option<String>,
    pub span: Option<String>,
}

/// Read leniently, as [`NotRefusal`] is and for its reason: an entry that is not a mapping, or a
/// key that is not a string, is an entry with that key absent, never an unreadable node.
impl<'de> Deserialize<'de> for Withheld {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let entry = crate::yaml::Value::deserialize(d)?;
        let key = |k: &str| {
            entry
                .get(k)
                .and_then(crate::yaml::Value::as_str)
                .map(str::to_string)
        };
        Ok(Self {
            relationship: key("relationship"),
            span: key("span"),
        })
    }
}

/// A corpus node: `.yidam/corpus/<class>/<name>.yml`.
#[derive(Debug, Clone, PartialEq, Default, Deserialize)]
pub struct CorpusInstance {
    pub class: Option<String>,
    pub label: Option<String>,
    pub description: Option<String>,
    /// The typed fields the class declares, as the instance actually wrote them.
    ///
    /// Untyped because the *ontology* is the type: keys and value shapes are declared per
    /// class in `<class>.ont.yml`, so a struct here would be a second, weaker declaration of
    /// the same thing.
    #[serde(default)]
    pub properties: Option<crate::yaml::Mapping>,
    #[serde(default)]
    pub links: Option<Vec<CorpusLink>>,
    #[serde(default)]
    pub cites: Option<Vec<ExternalCitation>>,
    /// References this node makes to things that are not nodes: an issue, a crate, a catalog
    /// entry, a decision. Each entry is a reference in RFC-0032's grammar, as a string.
    ///
    /// **Named because it needs to be a destination, not a convention.** A `references:` key
    /// already survived here through `extra`'s `#[serde(flatten)]`, which is exactly how
    /// `[unentered]` happened one layer up: a corpus invented a mark, the tooling assigned it a
    /// meaning nobody chose, and the exit was structure beside the tag. A field that is named is
    /// one a check can read and a migration can write.
    ///
    /// **Strings, not a struct.** [`crate::uri::parse_reference`] is the reader, and a struct here
    /// would be a second encoding of the identifier the grammar already spells — the defect
    /// RFC-0032 exists to end, reproduced inside its own solution. `cites:` keeps its four fields
    /// because it means something narrower: a *node* in another corpus at a known revision.
    ///
    /// Measured before it was added (#783): 496 references across five corpora are currently
    /// written inside evidence-tag brackets, where nothing can read them — 252 issues, 204 repo
    /// paths, 32 crate items, 8 catalog entries. Three corpora that write tags write no details at
    /// all, so this is a place for a practice that exists rather than a field asking for one.
    #[serde(default)]
    pub references: Option<Vec<String>>,
    /// The refusals this node's prose makes, each quoted verbatim (RFC-0045).
    ///
    /// Named for `references:`'s reason: the key already survived through `extra`, and a field
    /// that is named is one a check can read and a migration can write. `yidam derive check`
    /// reads it to decide which refusals an artifact citing this node must answer.
    #[serde(default)]
    pub refuses: Option<Vec<Refusal>>,
    /// The paragraphs a person ruled are not refusals, each quoted verbatim (RFC-0057).
    ///
    /// `lint`'s `refusal-undeclared` and `derive check`'s refusal proposer both skip a
    /// paragraph holding one of these spans, so a ruling made once stays made.
    #[serde(default)]
    pub not_refusals: Option<Vec<NotRefusal>>,
    /// The relationships its class authors that this node leaves unwritten, each with the span
    /// of its own prose that says why (#2052). `only-instance-of` reads it.
    #[serde(default)]
    pub withholds: Option<Vec<Withheld>>,
    /// Every other top-level key, kept rather than dropped. See the module note.
    #[serde(flatten)]
    pub extra: crate::yaml::Mapping,
}

/// Parse one corpus node.
///
/// **No `path` argument, and RFC-0013 specified one.** The only use a path had was deriving
/// the node's kind from its directory, which is the Markdown model's move and the one
/// RFC-0002 rejected by name when it made `class:` an explicit field. A parameter carried in
/// so it can be ignored is that model surviving as a signature. Where a caller does want the
/// directory as a fallback for an unstated `class:`, that is the caller's policy — it is
/// contested (#587) and it does not belong in the parser.
///
/// **Unparseable is the default instance, not an error.** Every call site in the CLI already
/// spells this `yidam_core::yaml::from_str(&text).unwrap_or_default()`, ten times over. A node that
/// will not parse is reported by the gate that reads it, and a parser that panicked or
/// returned `Err` here would take a whole corpus down for one bad file.
pub fn parse_instance(text: &str) -> CorpusInstance {
    crate::yaml::from_str(text).unwrap_or_default()
}

impl CorpusInstance {
    /// This node as one JSON object, which is the cross-language form of the contract.
    ///
    /// `extra` is a named field here and a `#[serde(flatten)]` on the struct, so the two
    /// forms differ deliberately: flattening is how the keys are *read*, and nesting is how
    /// they are *compared*. A fixture that could not tell a declared key from a coined one
    /// would pass while the split it exists to check was broken.
    pub fn to_json(&self) -> serde_json::Value {
        fn yaml_to_json(v: &crate::yaml::Value) -> serde_json::Value {
            serde_json::to_value(v).unwrap_or(serde_json::Value::Null)
        }
        serde_json::json!({
            "class": self.class,
            "label": self.label,
            "description": self.description,
            "properties": self.properties.as_ref().map(|m| {
                yaml_to_json(&crate::yaml::Value::Mapping(m.clone()))
            }),
            "links": self.links.as_ref().map(|links| {
                links
                    .iter()
                    .map(|l| {
                        serde_json::json!({
                            "target": l.target,
                            "relationship": l.relationship,
                            "claim_tag": l.claim_tag.as_ref().map(yaml_to_json),
                            "source": l.source,
                        })
                    })
                    .collect::<Vec<_>>()
            }),
            "references": self.references,
            "refuses": self.refuses.as_ref().map(|refuses| {
                refuses
                    .iter()
                    .map(|r| serde_json::json!({ "span": r.span, "inference": r.inference }))
                    .collect::<Vec<_>>()
            }),
            "not_refusals": self.not_refusals.as_ref().map(|rulings| {
                rulings
                    .iter()
                    .map(|r| serde_json::json!({ "span": r.span }))
                    .collect::<Vec<_>>()
            }),
            "withholds": self.withholds.as_ref().map(|withheld| {
                withheld
                    .iter()
                    .map(|w| serde_json::json!({ "relationship": w.relationship, "span": w.span }))
                    .collect::<Vec<_>>()
            }),
            "cites": self.cites.as_ref().map(|cites| {
                cites
                    .iter()
                    .map(|c| {
                        serde_json::json!({
                            "package": c.package,
                            "node": c.node,
                            "commit": c.commit,
                            "tag": c.tag,
                            "span": c.span,
                        })
                    })
                    .collect::<Vec<_>>()
            }),
            "extra": yaml_to_json(&crate::yaml::Value::Mapping(self.extra.clone())),
        })
    }
}
