//! `yidam schema` — emit JSON Schema for the corpus shapes.
//!
//! Yidam defines what a node and a class definition are; a derived repo should not have to
//! restate that in order to get validation while typing. One repository derived from this
//! template wrote its own generator against a hand-maintained zod mirror of these shapes,
//! which works exactly until the mirror drifts.
//!
//! The schemas are written into the repo rather than served, because an editor mapping has
//! to name a path. They are generated output: regenerate rather than edit.
//!
//! **A file this command did not write is the repository's, and is left alone.** Every file
//! written here carries [`MARKER`] in its `$comment`. One derived repository compiles its
//! own, stricter schemas into `.yidam/schemas/` from the zod mirror its web editor validates
//! with, and every `mise run schema` put the generic ones back (#1057) — silently, so the
//! damage was caught by a test comparing the two documents whole, and the repository grew a
//! second task file whose only job was to make the inherited task refuse. Now a target
//! without the marker refuses the whole run before anything is written, and `--force` is the
//! override for the one legitimate case: a file an earlier release wrote before it marked
//! them.

use anyhow::{Context, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

use crate::paths::resolve_root;

pub fn schemas_dir(root: &Path) -> PathBuf {
    root.join(".yidam").join("schemas")
}

fn non_empty_string() -> Value {
    json!({ "type": "string", "minLength": 1 })
}

/// The `aliases:` shape, on a node and on a class alike (RFC-0076).
///
/// The schema states the entry's form, and `alias-declaration-invalid` judges what a shape
/// cannot: a name of punctuation alone, a name equal to the label, a repeat.
fn aliases(owner: &str) -> Value {
    json!({
        "type": "array",
        "default": [],
        "description": format!(
            "Other names {owner} goes by, beside its label (RFC-0076): a former name, an \
             abbreviation, a variant spelling. Each is a string, or a `name` with a `kind`. \
             Names are compared as labels are, with case and prose punctuation folded; \
             `alias-declaration-invalid` reports an entry equal to the label or to another \
             entry."
        ),
        "items": {
            "oneOf": [
                non_empty_string(),
                {
                    "type": "object",
                    "properties": {
                        "name": non_empty_string(),
                        "kind": {
                            "type": "string",
                            "enum": ["former", "abbreviation"],
                            "description": "`former` for a name it used to have, \
                                            `abbreviation` for a shortened form. Left out \
                                            for any other variant."
                        }
                    },
                    "required": ["name"],
                    "additionalProperties": false
                }
            ]
        }
    })
}

/// The shape a value of `type: claim` may take — one standing, or a list of them.
///
/// **Not an `enum`, and the reason is that the reader is not one either.**
/// [`crate::claims::parse_tag`] accepts the bare `open` a typed vocabulary stores, the
/// `[open]` a corpus writes after being told the scan needs brackets, and a *qualified* tag
/// like `[verified — as proposed]`, whose detail is free text. An enum of the six bare and
/// bracketed spellings would underline, in the editor, a tag every counter in this repository
/// reads — and the pattern that admits the qualifier admits everything after the standing
/// anyway. What the schema can say without guessing is that the value opens with one of the
/// three, and `edge-untagged` reports the rest.
fn claim_standing() -> Value {
    let one = json!({
        "type": "string",
        "pattern": "^\\[?(verified|inference|open)",
        "description": "An evidence standing: `verified`, `inference` or `open` — bare, \
                        bracketed, or bracketed with a detail that narrows what is \
                        asserted. `yidam lint` grades the value with the same reader that \
                        grades a node's `type: claim` property, and the reports read it — a \
                        tagged edge is counted by `status` and `corpus-index` and served by \
                        the MCP `claims` and `open_questions` tools."
    });
    json!({
        "anyOf": [one, { "type": "array", "minItems": 1, "items": one }]
    })
}

/// Schema for a corpus instance — `.yidam/corpus/<class>/<instance>.yml`.
pub fn corpus_node_schema() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "yidam corpus node",
        "description": "One node in .yidam/corpus/<class>/. An instance of its directory's \
                        ontology class, carrying at least one outgoing link — a node with no \
                        outgoing edge is not in the graph.",
        "type": "object",
        "properties": {
            "class": non_empty_string(),
            "label": non_empty_string(),
            "description": non_empty_string(),
            "aliases": aliases("this node"),
            "properties": {
                "type": "object",
                "default": {},
                "additionalProperties": true
            },
            "links": {
                "type": "array",
                // The corpus's central invariant, stated where an editor can enforce it
                // as you type rather than when the gate runs.
                "minItems": 1,
                "items": {
                    "type": "object",
                    "properties": {
                        "target": non_empty_string(),
                        "relationship": non_empty_string(),
                        "note": { "type": "string" },
                        // An edge is a claim written as structure, so it may say at what
                        // standing (#587). Not `required`: the keys are a corpus's to adopt,
                        // and the gate that asks for them is a declaration in
                        // `universal.yml` rather than a shape every node must satisfy.
                        //
                        // These were the keys the closed shape below **rejected**. A corpus
                        // writing them got a red squiggle on the one practice the
                        // guidelines' own `An edge is a claim` section asks for, which is
                        // the failure the `additionalProperties: true` note describes
                        // arriving through the one sub-object that stayed closed.
                        "claim_tag": claim_standing(),
                        "source": {
                            "type": "string",
                            "minLength": 1,
                            "description": "What this edge rests on: a catalog entry by its \
                                            file stem, a catalog entry by a path written the \
                                            way `target` is, or a decision record by its \
                                            `id`. `edge-source-unresolved` reports a value \
                                            that names none of them, on every edge that \
                                            writes one; `edge-verified-unsourced` reports a \
                                            `verified` edge that writes none."
                        }
                    },
                    "required": ["target", "relationship"],
                    "additionalProperties": false
                }
            }
        },
        // `description` is **not** here, and its absence is the schema keeping step with the
        // gate. `missing-description` no longer asks for that key by name: it asks whether the
        // node has prose in any field the ontology declared, so a corpus writing `summary`
        // satisfies it. A schema still demanding `description` would underline, in the editor,
        // a node the build is happy with — the drift arriving from the direction nobody
        // watches, which is the failure the whole file is commented against.
        //
        // Nothing is lost that was being enforced: the check is `Warn` and has never gated.
        "required": ["class", "label", "links"],
        // Permissive, because nothing that reads a node enforces otherwise and a real corpus
        // does not look like the closed shape this used to declare.
        //
        // `CorpusInstance` has no `deny_unknown_fields`: unknown keys are ignored by design,
        // which is what makes a projecting consumer's provenance lossless. The claim reader
        // (`declared_values` in `claims/fields.rs`) reads a field its class declared at the
        // top of `properties:` or of the document, a field of a declared `list` in that
        // list's entries under `properties:`, and neither anywhere else. `properties:` is
        // therefore a home for a declared field, not a requirement, and no other key here
        // is one it looks inside.
        //
        // Measured: with `false`, one derived repository was rejected 117 nodes of 117
        // (`summary`, `findings`, `revisions`, `unfilled` at the top level), a projecting
        // consumer 199 of 199, and this repository's own recommendation contradicted itself
        // — `class-asserts-purpose` tells an author to move prose to `analytic_note`, which
        // the schema then called invalid.
        //
        // The harm was never a red squiggle. It is that the first thing a consumer does is
        // nest their data to make the squiggle stop, reshaping a corpus to satisfy a
        // validator no runtime consults — the same move `claims.rs` argues against.
        //
        // The sub-objects below stay closed: they are yidam's own vocabulary, they carry
        // enums, and no corpus measured violates one. `required` already catches a
        // misspelled key, so strictness here was buying almost nothing to begin with.
        "additionalProperties": true
    })
}

/// One field of a `list`'s record (RFC-0050): a property declaration without the flags
/// that are about a node — `prose`, `retrievable` — and without a nested list or quotation,
/// which `list-declaration-invalid` refuses. Not recursive for that reason.
fn list_field_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "name": non_empty_string(),
            "type": {
                "type": "string",
                "enum": yidam_core::ontology::LIST_ITEM_TYPES,
            },
            "description": { "type": "string" },
            "required": {
                "type": "boolean",
                "default": false,
                "description": "Whether every item carries this field."
            },
            "unit": { "type": "string" },
            "values": {
                "type": "array",
                "items": { "type": "string", "minLength": 1 }
            }
        },
        "required": ["name", "type"],
        "additionalProperties": false
    })
}

/// An edge's `qualifiers:` (RFC-0097), as `ClassEdge::qualifier_verdict` reads it.
///
/// Its own function because the class schema is at `json!`'s recursion limit.
fn link_qualifiers() -> Value {
    json!({
        "type": "array",
        "items": {
            "type": "object",
            "properties": {
                "name": {
                    "type": "string",
                    "pattern": crate::cmd::query::lang::IDENT_PATTERN,
                    "not": { "enum": crate::corpus::EDGE_KEYS }
                },
                "values": {
                    "type": "array",
                    "minItems": 1,
                    "uniqueItems": true,
                    "items": { "type": "string", "pattern": "\\S" }
                }
            },
            "required": ["name", "values"],
            "additionalProperties": false
        },
        "description": "The link qualifiers a link of this relationship \
                        may carry, beside `target` and `relationship` \
                        (RFC-0097): each a name and the closed set of \
                        strings it may hold. Optional on every link. \
                        `edge-qualifier-value` reports a value outside \
                        the set, `edge-key-undeclared` a key no entry \
                        names, and `edge-qualifier-invalid` a \
                        declaration that cannot be read or that the \
                        other end contradicts. `yidam query` filters a \
                        hop by one: `-permits[status=pending]->`. \
                        Either end of a relationship may declare them."
    })
}

/// Schema for a class definition — `.yidam/corpus/<class>.ont.yml`.
pub fn corpus_ontology_schema() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "yidam corpus ontology class",
        "description": "One class definition, .yidam/corpus/<class>.ont.yml. Declares what a \
                        kind of node is, the properties it may carry, and the relationships it \
                        may enter into.",
        "type": "object",
        "properties": {
            "class": non_empty_string(),
            "label": non_empty_string(),
            "description": non_empty_string(),
            "foundational_type": {
                "type": "object",
                "description": "Omitted entirely when the corpus chose no foundational alignment.",
                "properties": {
                    "ontology": { "type": "string", "enum": ["bfo", "ufo"] },
                    "type": non_empty_string(),
                    "iri": {
                        "type": "string",
                        "description": "The IRI this type has in that ontology, when the \
                                        corpus has looked it up — `export-rdf` emits it as \
                                        `skos:exactMatch`. Optional: the alignment is worth \
                                        stating without it, and deriving one from `type` \
                                        would mean a BFO and gUFO term table in the binary, \
                                        wrong the moment either is revised."
                    }
                },
                "required": ["ontology", "type"],
                "additionalProperties": false
            },
            "refusals": {
                "type": "object",
                "description": "What this corpus has said about proposing refusals in its own \
                                prose (RFC-0057). Absent is the common case and nothing is \
                                proposed.",
                "properties": {
                    "propose": {
                        "type": "boolean",
                        "default": false,
                        "description": "Whether `refusal-undeclared` names, at Info, each \
                                        paragraph that reads like a refusal and holds no \
                                        `refuses:` or `not_refusals:` span. Absent means \
                                        false: the proposer is wrong four times in ten, so \
                                        it runs only where a corpus asked for it."
                    }
                },
                "additionalProperties": false
            },
            "properties": {
                "type": "array",
                "default": [],
                "items": {
                    "type": "object",
                    "properties": {
                        "name": non_empty_string(),
                        "type": {
                            "type": "string",
                            "enum": ["string", "date", "number", "ref", "text", "claim", "quotation", "list"],
                            "description": "`claim` marks a property whose value IS an \
                                            evidence tag — `verified`, `inference`, or \
                                            `open` — rather than prose that mentions one. \
                                            Declaring it is what lets a corpus with a typed \
                                            claim vocabulary be counted at all: without it, \
                                            only the bracketed token in serialized text is \
                                            seen, and a consumer storing `claim_tag: open` \
                                            had 2 of its 26 open questions found. \
                                            `quotation` marks a value that is a verbatim \
                                            span of a catalogued document, written \
                                            `{of, span, sha256?}`; lint holds the span to \
                                            the artifact's cached bytes (RFC-0046). \
                                            `list` marks a value that is a non-empty list, \
                                            of the scalar `items:` names or of the record \
                                            `fields:` declares (RFC-0050)."
                        },
                        "items": {
                            "type": "string",
                            "enum": yidam_core::ontology::LIST_ITEM_TYPES,
                            "description": "The type every item of a `list` has. The list's \
                                            `values:` and `unit:` apply to each item. \
                                            Exclusive with `fields:`, and meaningful on \
                                            `list` only."
                        },
                        "fields": {
                            "type": "array",
                            "items": list_field_schema(),
                            "description": "The fields of the record every item of a `list` \
                                            is, in the grammar a property is declared in. \
                                            Declaring one closes the record: `property-type` \
                                            reports an item key no field names, as \
                                            `undeclared-property` reports an instance key no \
                                            property names. A `claim` field is the standing \
                                            of the entry, not of the node, and an entry with \
                                            one resolves its `source` key as a link's \
                                            `source:` resolves. Exclusive with `items:`, and \
                                            meaningful on `list` only."
                        },
                        "description": non_empty_string(),
                        "required": {
                            "type": "boolean",
                            "default": false,
                            "description": "Whether every instance of this class must \
                                            carry the property. `missing-property` gates on \
                                            a property declared `true`, reports one that \
                                            says nothing, and is silent on one declared \
                                            `false`. The compiled class schema lists \
                                            exactly the `true` ones as JSON Schema \
                                            `required` — one declaration deciding both, so \
                                            the editor and the gate cannot disagree. Absent \
                                            is not required: every corpus predating this \
                                            field was written where the question could not \
                                            be asked, and defaulting to true would demand a \
                                            declaration nobody made. Write `false` to say \
                                            an instance may omit it and nothing is owed."
                        },
                        "prose": {
                            "type": "boolean",
                            "default": false,
                            "description": "Whether this property's value is prose, and so \
                                            part of what the node says rather than a field \
                                            about it. A flagged property is read by \
                                            `node-too-long`, by `missing-description`, and \
                                            by `embed` — which means a corpus that flags \
                                            one must re-embed, because node text is what an \
                                            index is built from. Measured over sixteen \
                                            corpora: 68.6% of nodes carry a block scalar \
                                            nested inside another key and 83% of that is \
                                            under `properties`, none of which any prose \
                                            reader could see. Absent means false, for \
                                            `required`'s reason. It is a flag beside `type` \
                                            rather than a type of its own because \
                                            prose-ness is orthogonal to what a value is: \
                                            `method` and `identifier` are both strings."
                        },
                        "retrievable": {
                            "type": "boolean",
                            "default": false,
                            "description": "Whether this property's value belongs in the \
                                            node's embedding though it is not prose. \
                                            Identifiers, codes and units are the part of a \
                                            corpus most likely to be typed verbatim into a \
                                            query, and they were the part excluded: a gage \
                                            declaring `parameter: 00060` and `units: cubic \
                                            feet per second` had neither string in its \
                                            vector, so a query for either could not reach \
                                            the node that writes it. A third flag rather \
                                            than a second meaning for `prose`, because \
                                            `prose` does not stay in the embedding — it is \
                                            also `node-too-long` counting the code toward \
                                            the node's length and `missing-description` \
                                            accepting a node that says nothing but the \
                                            code. Prose is already retrievable, so flagging \
                                            a prose property here is redundant rather than \
                                            wrong. `embed` is the only reader, which means a \
                                            corpus that flags one must re-embed and no \
                                            report changes. Absent means false, for \
                                            `required`'s reason."
                        },
                        "unit": {
                            "type": "string",
                            "description": "The unit a `number` is written in — `km`, \
                                            `cfs`, `USD` — or absent for a dimensionless \
                                            quantity. A unit is a fact about the column, not \
                                            the cell: instances carry bare numbers, and the \
                                            compiled class schema publishes this as \
                                            `x-yidam-unit`, an annotation like \
                                            `x-yidam-edges` that an editor can show and no \
                                            validator treats as a constraint. Meaningful on \
                                            `number` only; a unit on any other type is \
                                            carried and ignored. `metric-sums-a-ratio` \
                                            reads it: a `sum` metric over a property whose \
                                            unit is `percent`, `%` or `ratio` is warned on."
                        },
                        "values": {
                            "type": "array",
                            "items": { "type": "string", "minLength": 1 },
                            "description": "The closed set a `string` may hold — \
                                            `[extant, demolished, ruin]` — or absent for an \
                                            unbounded one. Declaring it closes it: \
                                            `property-type` reports an instance holding a \
                                            value outside the set, and the compiled class \
                                            schema carries it as `enum`, so the editor and \
                                            the gate refuse the same value. There is no \
                                            open marker, because an open list is the \
                                            description again — which is where 40 \
                                            properties across seven corpora spelled a set \
                                            nothing read, while 33 instances drifted off \
                                            it. Matched exactly, as written. An empty list \
                                            declares no set. Meaningful on `string` only; \
                                            a set on any other type is carried and ignored."
                        }
                    },
                    "required": ["name", "type", "description"],
                    "additionalProperties": false
                }
            },
            "edge_policy": {
                "type": "string",
                "enum": ["characteristic", "exhaustive"],
                "description": "Whether `edges` bounds the vocabulary or describes it. \
                                `exhaustive` closes it: a relationship outside the list is \
                                an error, because the class said it would be. \
                                `characteristic` says `edges` names what the class is \
                                *defined by*, and a relationship outside it is a deliberate \
                                coinage — none are reported. Omitting the field is neither: \
                                an undeclared relationship is reported and does not gate, \
                                because naming the relationships a class enters into never \
                                claimed the list was complete. Declared here so a misspelled \
                                policy is underlined as it is typed — `unlicensed-edge` \
                                reads an unrecognized value as absent rather than gating on \
                                a typo."
            },
            "outgoing": {
                "type": "string",
                "enum": ["required", "optional"],
                "default": "required",
                "description": "Whether an instance must carry an outgoing link. `optional` \
                                exempts this class from `orphan-out`: a root, a glossary \
                                entry, a terminal source nothing further is said about. Per \
                                class rather than per node, so the exemption is reviewed in \
                                the ontology instead of written on every instance. Declared \
                                here so a misspelling is underlined rather than read as \
                                `required` without a word."
            },
            "prose": {
                "type": "array",
                "default": [],
                "items": { "type": "string", "minLength": 1 },
                "description": "Top-level keys this class's instances carry as prose, beyond \
                                `description` — `summary`, `findings`, `analytic_note`. What \
                                a length ceiling counts and what `missing-description` looks \
                                in. `description` is always prose and never has to be listed; \
                                naming other keys does not unname it. Declared because a \
                                blessed list of names is what rejected 117 nodes of 117 in a \
                                corpus that had coined its own."
            },
            "max_lines": {
                "type": "integer",
                "minimum": 1,
                "description": "The longest an instance of this class may be, in lines. \
                                `node-too-long` reports an instance over it and does not \
                                gate; a class that omits the field is not checked at all. \
                                There is no default, and that is measured rather than \
                                timid: the bootstrap rubric caps a node at 40 lines and 335 \
                                of 410 nodes across five real corpora exceed it once they \
                                have grown, while the same corpora at genesis run to a \
                                median of 35. The length an instance should be is a \
                                question about the class — a statutory obligation quoting \
                                the text it arises from is not the length of a person — so \
                                the class is where the number lives. Declared here so a \
                                misspelling is underlined as it is typed rather than \
                                silently read as no ceiling at all."
            },
            "interval": {
                "type": "object",
                "description": "Which two `date` properties bound an instance in time, and \
                                optionally the relationship over which no two instances may \
                                overlap. `interval-overlap` gates on an end before its start, \
                                and — with `exclusive_over` — on two instances linking one \
                                target by that relationship at once: two tenures of one \
                                office. Intervals are half-open and compared as `query` \
                                orders dates, at the precision both sides share; an absent \
                                end is still open. The names are declared because corpora \
                                spell the pair at least five ways. `capacity` names the \
                                target's property counting how many may hold it at once — \
                                `seats` on an office — so a board of three is not three \
                                overlaps; a target omitting it holds one. `complete` names \
                                the target's property marking its line of holders finished \
                                — `line_complete: true` — and `interval-gap` warns on a span \
                                inside that line held by fewer than it seats. A class that \
                                omits the field is not checked.",
                "properties": {
                    "start": non_empty_string(),
                    "end": non_empty_string(),
                    "exclusive_over": non_empty_string(),
                    "capacity": non_empty_string(),
                    "complete": non_empty_string()
                },
                "required": ["start", "end"],
                "additionalProperties": false
            },
            "implemented_by": {
                "type": "string",
                "minLength": 1,
                "description": "The `struct` or `enum` under `crates/` that implements this \
                                class, spelled as Rust spells it. `unimplemented-class` \
                                GATES on a class whose named type the tree does not define: \
                                the class stated a fact about the code, and a missing type \
                                contradicts it rather than merely omitting something. A \
                                class that omits the field is not checked, and that default \
                                is measured — across twelve derived corpora 129 of 157 \
                                declared classes have no type of their name, because an \
                                ontology models a domain while `crates/` models the pipeline \
                                that gathers evidence about it. Name the type rather than \
                                writing a flag: `HTTPServer` and `HttpServer` are two types \
                                and one kebab-case name, so a derived spelling would be a \
                                guess where this is a statement."
            },
            "edges": {
                "type": "array",
                "default": [],
                "items": {
                    "type": "object",
                    "properties": {
                        "relationship": non_empty_string(),
                        "target": non_empty_string(),
                        "direction": { "type": "string", "enum": ["out", "in"] },
                        "cardinality": {
                            "type": "string",
                            "enum": ["one", "zero-or-one", "one-or-more", "many"],
                            "description": "How many nodes each instance links to through \
                                            this relationship in this direction (RFC-0072). \
                                            The bound is on the relationship and direction, \
                                            not the target: every entry of one relationship \
                                            and direction declares the same value, or none \
                                            does, and `edge-cardinality-invalid` reports a \
                                            group that disagrees. Absent bounds nothing."
                        },
                        "acyclic": {
                            "oneOf": [
                                { "type": "boolean" },
                                {
                                    "type": "string",
                                    "pattern": "^[a-z0-9]+(-[a-z0-9]+)*$",
                                    "not": { "enum": ["true", "false", "y", "n", "yes", "no", "on", "off"] }
                                }
                            ],
                            "description": "`true` declares that following this relationship \
                                            never comes back to the node it left (RFC-0089). \
                                            `edge-cycle` reports, once each, every set of \
                                            nodes that reach one another by it. One entry \
                                            declaring it covers the whole relationship in \
                                            that direction. A kebab-case group name in place \
                                            of `true` walks every relationship naming that \
                                            group as one order, so a loop through two of \
                                            them is reported too (#2382). `false` or absent \
                                            checks nothing; a symmetric relationship, written \
                                            at both ends, does not declare it."
                        },
                        "qualifiers": link_qualifiers(),
                        "description": non_empty_string()
                    },
                    "required": ["relationship", "target", "direction"],
                    "additionalProperties": false
                }
            },
            "metrics": {
                "type": "array",
                "default": [],
                "description": "The figures this class's instances are aggregated into \
                                (RFC-0071): a `count` of instances, or the `sum`, `avg`, \
                                `min` or `max` of one `number` property, optionally split \
                                `by` one `string` property. A declaration about the class's \
                                instances, not a node class of its own. \
                                `metric-declaration-invalid` reports an entry that cannot \
                                be computed, and only that entry.",
                "items": {
                    "type": "object",
                    "properties": {
                        "name": non_empty_string(),
                        "aggregate": {
                            "type": "string",
                            "enum": ["count", "sum", "avg", "min", "max"]
                        },
                        "over": {
                            "type": "string",
                            "minLength": 1,
                            "description": "The `number` property reduced. Required on \
                                            every aggregate but `count`, and refused on \
                                            `count`."
                        },
                        "by": {
                            "type": "string",
                            "minLength": 1,
                            "description": "The `string` property the figure is split by. \
                                            Absent is one figure for the whole class."
                        },
                        "description": non_empty_string()
                    },
                    "required": ["name", "aggregate"],
                    "additionalProperties": false
                }
            },
            "aliases": aliases("this class"),
            "alias_properties": {
                "type": "array",
                "default": [],
                "description": "Properties whose values are further names of each instance \
                                (RFC-0076): a ticker, a former name kept as data. Each names a \
                                property this class declares, of type `string` or a `list` of \
                                `string`, and not `retrievable:`. An instance's values there \
                                are read as its aliases, under the same rules.",
                "items": non_empty_string()
            }
        },
        "required": ["class", "label", "description"],
        // Permissive for the same reason as the node schema, and measured the same way: a
        // derived repository carries `analytic_note` — the field `class-asserts-purpose`
        // recommends by name. `edge_policy` was the other half of this argument until the
        // gate started reading it; a field the checks depend on belongs in the schema, where
        // a typo in it is underlined rather than silently read as absent.
        // The `properties[]`, `edges[]` and `foundational_type` shapes below stay closed.
        "additionalProperties": true
    })
}

/// Schema for `.yidam/corpus/universal.yml` — properties any class may carry.
///
/// The corpus speaking about itself rather than about one of its classes. Publishing the
/// shape is what makes a malformed `pattern:` visible: the gate drops one it cannot compile
/// and reports the property instead of crashing, which is the safe direction but a silent
/// one, so the editor has to be the thing that says so.
pub fn corpus_universal_schema() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "yidam universal corpus properties",
        "description": "Properties any class may carry, whatever its own ontology declares. \
                        For apparatus that applies to every class — a field saying why a node \
                        is in the corpus at all — and for self-describing families like a \
                        fiscal-year snapshot, which recur but would mean editing every \
                        ontology each year to permit the next one. Absent is the common case.",
        "type": "object",
        "properties": {
            "prose": {
                "type": "array",
                "default": [],
                "items": { "type": "string", "minLength": 1 },
                "description": "Top-level keys any class's instances may carry as prose. The \
                                same argument the property list makes, one axis over: a \
                                `summary` every class writes would otherwise be declared \
                                sixteen times, and a seventeenth class would silently not \
                                have it. Unioned with each class's own `prose:`, and with \
                                `description`, which is always prose."
            },
            "edge_claims": {
                "type": "object",
                "description": "What this corpus has said about the standing of its own \
                                edges (#587). An edge is a claim written as structure, and \
                                the relationships that are bookkeeping rather than \
                                empirical — `instance-of`, `concerns`, `subject-of` — are \
                                authored by many classes at once, so naming them per class \
                                would be the same repetition the property list exists to \
                                avoid. Absent is the common case and nothing is checked.",
                "properties": {
                    "required": {
                        "type": "boolean",
                        "default": false,
                        "description": "Whether an edge outside `structural:` must carry \
                                        `claim_tag`. Absent means false: every corpus \
                                        written before the field existed tags no edges, so \
                                        a default of true would open with one finding per \
                                        edge in the graph. `edge-untagged` runs only where \
                                        this is true; `edge-verified-unsourced`, \
                                        `edge-standing-unheld` and `edge-source-unresolved` \
                                        need no declaration, because an edge that wrote a \
                                        standing or a source opted in by writing it."
                    },
                    "structural": {
                        "type": "array",
                        "default": [],
                        "items": non_empty_string(),
                        "description": "Relationships that assert nothing about the world \
                                        and are exempt from tagging. A separate key from \
                                        `required:` on purpose: recording which verbs are \
                                        bookkeeping is a fact about the vocabulary, and it \
                                        must not switch a gate on as a side effect. An \
                                        exemption is from being *asked* for a standing: an \
                                        edge here that writes one is still read on it, by \
                                        `edge-verified-unsourced` and \
                                        `edge-standing-unheld` both."
                    }
                },
                "additionalProperties": false
            },
            "properties": {
                "type": "array",
                "default": [],
                "items": {
                    "type": "object",
                    "properties": {
                        "name": non_empty_string(),
                        "pattern": {
                            "type": "string",
                            "format": "regex",
                            "description": "A regular expression over the property NAME, in \
                                            the dialect `patternProperties` uses — the \
                                            compiled class schemas carry it unchanged. \
                                            Anchor it: an unanchored pattern licenses every \
                                            name that merely contains a match."
                        },
                        "type": {
                            "type": "string",
                            "enum": ["string", "date", "number", "ref", "text", "claim", "quotation", "list"],
                            "description": "Universal does not mean untyped — `property-type` \
                                            checks these exactly as it checks a class's own, \
                                            and a class naming the same property wins."
                        },
                        "description": non_empty_string()
                    },
                    "required": ["type", "description"],
                    // Exactly one of the two. A declaration naming neither matches nothing
                    // and is dropped; one naming both would be two declarations wearing a
                    // single `type`.
                    "oneOf": [
                        { "required": ["name"], "not": { "required": ["pattern"] } },
                        { "required": ["pattern"], "not": { "required": ["name"] } }
                    ],
                    "additionalProperties": false
                }
            }
        },
        "additionalProperties": false
    })
}

/// Schema for a catalog entry's frontmatter — `.yidam/catalog/<slug>.md`.
pub fn catalog_entry_schema() -> Value {
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "yidam catalog entry frontmatter",
        "description": "The YAML frontmatter of a source in .yidam/catalog/. Describes where \
                        knowledge came from, not the knowledge itself.",
        "type": "object",
        "properties": {
            "name": non_empty_string(),
            "description": non_empty_string(),
            "type": { "type": "string", "enum": crate::parse::CATALOG_TYPES },
            "obtained": {
                "type": "boolean",
                "description": "Absent means yes. `false` declares a source registered ahead of \
                                the extraction that will use it — which exempts it from \
                                catalog-uncited and makes citing it an error."
            },
            "location": {
                "type": "array",
                "items": {
                    "type": "object",
                    "properties": {
                        "kind": {
                            "type": "string",
                            "enum": crate::parse::CATALOG_LOCATION_KINDS
                        },
                        "value": non_empty_string(),
                        "description": { "type": "string" },
                        "commit": {
                            "type": "string",
                            "pattern": "^[0-9a-f]{7,40}$",
                            "description": "Optional, on a `file` location. The commit the file \
                                            was read at, in full (40 hex digits); `value` is \
                                            then a path from the repository's top level. \
                                            RFC-0051."
                        },
                        "repo": {
                            "type": "string",
                            "minLength": 1,
                            "description": "Optional, with `commit`. A dependency name in \
                                            `.yidam/tonpa.toml`; absent means this repository."
                        },
                        "symbol": {
                            "type": "string",
                            "minLength": 1,
                            "description": "Optional, with `commit`. A `::`- or `.`-separated \
                                            path whose last segment must occur as a word in \
                                            the file at `commit`."
                        }
                    },
                    "required": ["kind", "value"],
                    "additionalProperties": false
                }
            },
            "artifacts": {
                "type": "array",
                "description": "Optional. What this entry has actually obtained, by content \
                                address. This is what makes `obtained: true` demonstrable \
                                rather than asserted — the digest names the bytes. The bytes \
                                themselves live in a vault; the repository keeps the record.",
                "items": {
                    "type": "object",
                    "properties": {
                        "sha256": {
                            "type": "string",
                            "pattern": "^[0-9a-f]{64}$",
                            "description": "64 lowercase hex characters. Lowercase because hex \
                                            is case-insensitive and a content-addressed store \
                                            is not — two spellings would be two keys for one \
                                            artifact."
                        },
                        "bytes": { "type": "integer", "minimum": 0 },
                        "media_type": non_empty_string(),
                        "retrieved": {
                            "type": "string",
                            "description": "YYYY-MM-DD. When these bytes were obtained — \
                                            distinct from the entry's own `retrieved:`, which \
                                            is about the record."
                        },
                        "from": {
                            "description": "An index into this entry's `location` list, or a \
                                            literal URL for bytes obtained from somewhere it \
                                            does not list.",
                            "oneOf": [
                                { "type": "integer", "minimum": 0 },
                                non_empty_string()
                            ]
                        },
                        "resource": {
                            "type": "string",
                            "minLength": 1,
                            "description": "Which of the resources at `from` these bytes are, \
                                            when that origin serves more than one: the query \
                                            an API was asked, the file a download page \
                                            listed. A new digest is a new version only of a \
                                            record with the same origin and resource."
                        },
                        "same_text_as": {
                            "type": "string",
                            "pattern": "^[0-9a-f]{64}$",
                            "description": "The `sha256` of the earlier record these bytes \
                                            read the same as. `yidam catalog fetch` writes it \
                                            when the bytes changed and what they say did \
                                            not. Such a record supersedes nothing."
                        },
                        "vault": {
                            "type": "string",
                            "description": "Which store these bytes may be kept in. `none` \
                                            means the local cache and nowhere else, and is \
                                            spelled rather than omitted so that \"nobody has \
                                            decided\" and \"decided to keep it here\" are \
                                            different states."
                        },
                        "redistributable": {
                            "type": "boolean",
                            "description": "Whether these bytes may leave this machine at all. \
                                            A licensing fact about the source, which overrides \
                                            `vault` — a route is edited casually and a licence \
                                            is not something that edit may undo."
                        },
                        "text": {
                            "type": "object",
                            "description": "A text reading as entries before #1318 recorded \
                                            it. Read still; `catalog extract` now writes \
                                            `readings:`.",
                            "properties": {
                                "sha256": { "type": "string", "pattern": "^[0-9a-f]{64}$" },
                                "extractor": non_empty_string()
                            },
                            "additionalProperties": false
                        },
                        "readings": {
                            "type": "array",
                            "description": "Derived readings of these bytes (RFC-0048 §6): a \
                                            PDF's text, a source pack's extract. Each names \
                                            its own digest, its media type, and what took it.",
                            "items": {
                                "type": "object",
                                "properties": {
                                    "sha256": { "type": "string", "pattern": "^[0-9a-f]{64}$" },
                                    "media_type": non_empty_string(),
                                    "by": {
                                        "type": "string",
                                        "minLength": 1,
                                        "description": "`<crate> <version>` for an extractor; \
                                                        `<pack>@<version>/<transform>@sha256:<hash>` \
                                                        for a pack's transform."
                                    }
                                },
                                "required": ["sha256", "media_type", "by"],
                                "additionalProperties": false
                            }
                        }
                    },
                    "required": ["sha256"],
                    "additionalProperties": false
                }
            }
        },
        "required": ["name", "description"],
        "additionalProperties": true
    })
}

/// Schema for the authorship manifest — `.yidam/authorship.yml`.
///
/// Each kind requires the field that names who can act on a finding inside it, and
/// `additionalProperties: false` makes `why:` under `generated:` an error while typing
/// rather than at the gate. That is the whole weight of the mechanism: a region declared
/// without an addressee is a request for silence wearing a provenance label.
pub fn authorship_schema() -> Value {
    let region = |field: &str, description: &str| {
        json!({
            "type": "object",
            "properties": {
                "path": {
                    "type": "string",
                    "minLength": 1,
                    "description": "Repo-root-relative. Covers itself and everything under \
                                    it, matched on path components — `docs/ref` does not \
                                    cover `docs/reference/`."
                },
                field: { "type": "string", "minLength": 1, "description": description }
            },
            "required": ["path", field],
            "additionalProperties": false
        })
    };
    json!({
        "$schema": "https://json-schema.org/draft/2020-12/schema",
        "title": "yidam authorship manifest",
        "description": "What in this repository is not authored here. Checks that read prose \
                        skip or re-address these regions. `.yidam/.vendor/` and `.yidam/tonpa/*/` \
                        are built in and are not declared here.",
        "type": "object",
        "properties": {
            "generated": {
                "type": "array",
                "default": [],
                "description": "Written by this repository's own tooling. A defect here is \
                                the generator's; it is reported at info severity so it can \
                                be routed, not silenced.",
                "items": region("by", "The command that writes this region.")
            },
            "imported": {
                "type": "array",
                "default": [],
                "description": "Copied from elsewhere and not modified. A defect here is \
                                upstream's, and editing the file to satisfy a linter \
                                falsifies the record it exists to keep.",
                "items": region("from", "What this is a copy of, and as of when.")
            },
            "excluded": {
                "type": "array",
                "default": [],
                "description": "Neither generated nor imported. The escape hatch, named as \
                                one: the only kind that is not read at all.",
                "items": region("why", "Why this region is not linted.")
            }
        },
        "additionalProperties": false
    })
}

/// Every schema yidam emits, as `(filename, glob it validates, body)`.
pub fn all() -> Vec<(&'static str, &'static str, Value)> {
    vec![
        (
            "corpus-node.json",
            ".yidam/corpus/*/*.yml",
            corpus_node_schema(),
        ),
        (
            "corpus-ontology.json",
            ".yidam/corpus/*.ont.yml",
            corpus_ontology_schema(),
        ),
        (
            "corpus-universal.json",
            ".yidam/corpus/universal.yml",
            corpus_universal_schema(),
        ),
        (
            "catalog-entry.json",
            ".yidam/catalog/*.md",
            catalog_entry_schema(),
        ),
        (
            "authorship.json",
            ".yidam/authorship.yml",
            authorship_schema(),
        ),
    ]
}

/// The `yaml.schemas` mapping an editor needs to apply these while typing.
///
/// Read by `yaml-language-server`, which ships inside the Red Hat YAML extension for VS
/// Code and is reachable from Neovim and Helix over LSP. Editors using none of these still
/// get the check from `yidam lint`. `yidam schema --settings` asks it of the root it resolved;
/// this form, of the working directory, is the tests'.
#[cfg(test)]
pub fn editor_settings() -> Value {
    editor_settings_for(&crate::paths::working_root().unwrap_or_default())
}

/// The mapping, including one entry per compiled class.
///
/// A per-class schema is worth exactly as much as the editor's willingness to apply it, and
/// an editor applies what a glob names. `.yidam/corpus/<class>/*.yml` is the glob, which is
/// also how `graph-check` decides which class governs an instance — so the validation while
/// typing and the validation at the gate are keyed the same way.
#[cfg(test)]
pub fn editor_settings_for(root: &Path) -> Value {
    settings_mapping(root, repository_owns(root)).0
}

/// Whether `.yidam/config.toml` declares `[schema] owner = "repository"` (RFC-0066 §4).
/// A config that does not parse reads as the default here; the writing path of
/// `yidam schema` loads it strictly and fails on it.
fn repository_owns(root: &Path) -> bool {
    crate::config::Config::at(root)
        .strict()
        .is_ok_and(|c| c.schema.owner == crate::config::SchemaOwner::Repository)
}

/// The editor mapping, and the schema files present under a name yidam does not know.
///
/// With `existing_only`, a path is mapped only when its file is there: a repository that
/// owns `.yidam/schemas/` need not write the generic set, and a mapping to a missing file
/// sends the editor nowhere. The second value is empty unless `existing_only`.
fn settings_mapping(root: &Path, existing_only: bool) -> (Value, Vec<String>) {
    let dir = schemas_dir(root);
    let mut schemas = serde_json::Map::new();
    let mut known = std::collections::BTreeSet::new();
    let generic = all()
        .into_iter()
        .map(|(f, g, _)| (f.to_string(), g.to_string()));
    let (compiled, unreadable) = compiled_classes(root);
    // An unreadable class maps nothing, but its file is still one yidam knows: a schema
    // left from an earlier run is not reported as a stranger's.
    known.extend(unreadable.into_iter().map(|u| u.file));
    let classes = compiled.into_iter().map(|(f, g, _)| (f, g));
    for (file, glob) in generic.chain(classes) {
        known.insert(file.clone());
        // The catalog schema describes frontmatter inside markdown, which
        // yaml-language-server cannot apply to a .md file; it is emitted for use by
        // other tooling and deliberately not mapped here.
        if file == "catalog-entry.json" || (existing_only && !dir.join(&file).is_file()) {
            continue;
        }
        schemas.insert(format!("./.yidam/schemas/{file}"), json!(glob));
    }
    let unknown = if existing_only {
        present_schemas(&dir)
            .into_iter()
            .filter(|f| !known.contains(f))
            .collect()
    } else {
        vec![]
    };
    let settings = json!({
        "yaml.schemas": schemas,
        "files.associations": { "*.ont.yml": "yaml" }
    });
    (settings, unknown)
}

/// Every `.json` under `dir`, one level of subdirectory deep (where `class/` lives), as a
/// path relative to it.
fn present_schemas(dir: &Path) -> Vec<String> {
    let mut out = vec![];
    let Ok(entries) = std::fs::read_dir(dir) else {
        return out;
    };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let path = e.path();
        if path.is_dir() {
            for f in std::fs::read_dir(&path).into_iter().flatten().flatten() {
                let sub = f.file_name().to_string_lossy().to_string();
                if f.path().is_file() && sub.ends_with(".json") {
                    out.push(format!("{name}/{sub}"));
                }
            }
        } else if name.ends_with(".json") {
            out.push(name);
        }
    }
    out.sort();
    out
}

/// One compiled schema per class, from the corpus's own ontology.
///
/// The four schemas above describe what yidam defines — what *a* node is. These describe
/// what this corpus declared: that a `gage` carries a `parameter` typed `string` and a
/// `claim_tag` typed `claim`. Until they existed, `.ont.yml` was a schema written in a
/// format only yidam's own walker read, and a consumer wanting to validate an instance had
/// to either link against yidam or re-derive the rules — which is how a mirror drifts.
///
/// **Compiled by `yidam_core::ontology`, not here.** The CLI is a consumer of the
/// compiler like any other, so the schema the gate publishes and the schema an SDK
/// produces cannot come apart. That is the whole point of compiling the ontology rather
/// than describing it.
pub fn class_schemas(root: &Path) -> Vec<(String, String, Value)> {
    compiled_classes(root).0
}

/// Carry the corpus's link qualifiers into the schema its nodes are edited against (RFC-0097).
///
/// `links[]` is closed, so without this the editor underlines a key `lint` accepts. One schema
/// serves every class and cannot see which class a target is, so each name is offered on every
/// link with every value any entry gives it. That is wider than the gate and never stricter: a
/// name on the wrong relationship, or a value from another's set, is `lint`'s to report.
///
/// A corpus that declares none gets the generic schema, byte for byte.
fn with_link_qualifiers(schema: &mut Value, root: &Path) {
    let classes: Vec<crate::corpus::Class> =
        crate::walk::walk_ont_files(&crate::paths::yidam_corpus_dir(root))
            .iter()
            .map(|path| {
                let rel = crate::paths::rel_to(root, path);
                crate::corpus::Class::parse(rel, std::fs::read_to_string(path).unwrap_or_default())
            })
            .collect();
    let link = &mut schema["properties"]["links"]["items"]["properties"];
    for (name, allowed) in crate::corpus::Qualifiers::of(&classes).names() {
        link[name] = match allowed.unreadable {
            true => json!({ "type": "string" }),
            false => json!({ "type": "string", "enum": allowed.values }),
        };
    }
}

/// A class file [`compiled_classes`] could not read, so compiled no schema for.
struct Unreadable {
    /// The class file, relative to the repository root.
    rel: String,
    /// The schema file it would have compiled to, `class/<name>.json`.
    file: String,
    reason: String,
}

/// The compiled class schemas, and the class files that did not parse.
///
/// **An unreadable class compiles to no schema (#1636).** It once compiled to an open one —
/// a `const` and nothing else — which an editor reads as a class that is silent on purpose.
/// `lint` reports the same file as `malformed-yaml`, from the same verdict.
fn compiled_classes(root: &Path) -> (Vec<(String, String, Value)>, Vec<Unreadable>) {
    let corpus = crate::paths::yidam_corpus_dir(root);
    // Folded into every compiled class, because the emitted schema must be **no stricter
    // than the checks**. `undeclared-property` stopped reporting a universal property; a
    // schema that still closed the bag against it would underline, in the editor, a field
    // the gate accepts — which is precisely the drift compiling the ontology exists to
    // prevent, arriving from the one direction nobody watches.
    let universal = crate::universal::Universal::load(root);
    let mut compiled = vec![];
    let mut unreadable = vec![];
    for path in crate::walk::walk_ont_files(&corpus) {
        let rel = crate::paths::rel_to(root, &path);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        // **The filename governs, not the `class:` field** (#1636). `corpus::Class` names a
        // class by its stem, the name `unknown-class` compares an instance's `class:`
        // against, and hands that stem to the SDK's reader. A compiler that followed the
        // field once emitted `class/station.json` for a class whose instances live in
        // `gage/`: a schema the editor applied to nothing.
        let read = crate::corpus::Class::parse(rel.clone(), text)
            .explained(&crate::newer::PinAt::Disk(root.to_path_buf()));
        let mut class = match read.contract() {
            Ok(class) => class,
            Err(reason) => {
                unreadable.push(Unreadable {
                    rel,
                    file: format!("class/{}.json", read.name),
                    reason,
                });
                continue;
            }
        };
        // Named universals join the class's own declarations before compiling, so the
        // SDK still receives one class and knows nothing about a corpus-level file —
        // the parity surface is unchanged. A class declaring the same name keeps its
        // own, matching `property-type`, where the more specific statement wins.
        for (name, property_type) in universal.named() {
            if class.properties.iter().any(|p| p.name == name) {
                continue;
            }
            class
                .properties
                .push(yidam_core::ontology::OntologyProperty {
                    name: name.to_string(),
                    property_type: property_type.to_string(),
                    description: "Declared for every class in .yidam/corpus/universal.yml"
                        .to_string(),
                    unit: String::new(),
                    values: vec![],
                    // `items:` and `fields:` are read from class files only (RFC-0050):
                    // `universal.yml` maps a name to a bare type.
                    items: String::new(),
                    fields: vec![],
                    // A universal is never required. `universal.yml` has no `required`
                    // field to say so with, and a property declared for EVERY class
                    // that every instance must also carry would gate the whole corpus
                    // on one line of a file most readers never open.
                    required: false,
                });
        }
        let mut schema = yidam_core::ontology::compile_class_schema(&class);
        with_pattern_properties(&mut schema, &universal);
        compiled.push((
            format!("class/{}.json", class.name),
            format!(".yidam/corpus/{}/*.yml", class.name),
            schema,
        ));
    }
    (compiled, unreadable)
}

/// Carry the corpus's universal *patterns* into a compiled class schema.
///
/// Applied after [`yidam_core::ontology::compile_class_schema`] rather than inside it,
/// which is the seam that keeps this out of the parity surface: the SDK compiles a class,
/// and a pattern permitted across every class is not a fact about any one of them.
///
/// **Only where the bag is closed.** A class declaring no properties emits no
/// `properties.properties` at all — silence is not a contract, and there is nothing there
/// to widen. Writing one would close a bag the compiler deliberately left open.
fn with_pattern_properties(schema: &mut Value, universal: &crate::universal::Universal) {
    // Compile the pattern types **through the SDK** rather than re-deriving what each maps
    // to: a synthetic class whose property names are the patterns themselves. The type
    // mapping is private to `compile_class_schema` and should stay that way, and a second
    // copy of it here would be a `date` accepting one thing in a class and another under a
    // pattern — the exact drift compiling the ontology exists to prevent.
    let synthetic = yidam_core::ontology::OntologyClass {
        properties: universal
            .patterns()
            .map(
                |(pattern, property_type)| yidam_core::ontology::OntologyProperty {
                    name: pattern.to_string(),
                    property_type: property_type.to_string(),
                    description: "Permitted for every class by .yidam/corpus/universal.yml"
                        .to_string(),
                    unit: String::new(),
                    values: vec![],
                    items: String::new(),
                    fields: vec![],
                    // A *pattern* is a permission, not a demand — the name is not even
                    // known until an instance writes one. Requiring it is not expressible
                    // and would not mean anything if it were.
                    required: false,
                },
            )
            .collect(),
        ..Default::default()
    };
    if synthetic.properties.is_empty() {
        return;
    }
    let compiled = yidam_core::ontology::compile_class_schema(&synthetic);
    let Some(patterns) = compiled
        .get("properties")
        .and_then(|p| p.get("properties"))
        .and_then(|p| p.get("properties"))
        .and_then(Value::as_object)
        .cloned()
    else {
        return;
    };
    let Some(bag) = schema
        .get_mut("properties")
        .and_then(|p| p.get_mut("properties"))
        .and_then(Value::as_object_mut)
    else {
        return;
    };
    bag.insert("patternProperties".into(), Value::Object(patterns));
}

/// What every file this command writes carries in its `$comment`, and what it looks for
/// before overwriting one.
///
/// `$comment` because it is the keyword draft 2020-12 reserves for exactly this: a note to
/// the schema's maintainers that no validator reads, so carrying it changes what nothing
/// accepts. A file in `.yidam/schemas/` without this line was written by something else — a
/// repository's own generator, or a release before the marker existed — and only the person
/// can tell those two apart, which is why the refusal names `--force` rather than guessing.
pub const MARKER: &str = "Generated by `yidam schema`. Regenerate rather than edit. A schema \
                          file without this line is the repository's own, and `yidam schema` \
                          refuses to overwrite it.";

/// The part of [`MARKER`] a later release may not change.
///
/// Recognized by prefix rather than equality, so the note can be reworded without disowning
/// every file the previous release wrote.
const MARKER_PREFIX: &str = "Generated by `yidam schema`";

/// The exact bytes `yidam schema` writes for one body: stamped, pretty, newline-terminated.
///
/// The spec asset commits these bytes for the repository-independent schemas, and its gate
/// compares them through this function, so the two cannot render differently.
pub fn render(body: Value) -> anyhow::Result<String> {
    Ok(format!("{}\n", serde_json::to_string_pretty(&stamp(body))?))
}

fn stamp(mut body: Value) -> Value {
    if let Some(map) = body.as_object_mut() {
        map.insert("$comment".into(), json!(MARKER));
    }
    body
}

/// Whether the file at `path` is one this command may not overwrite: present, and not
/// carrying [`MARKER_PREFIX`] in its `$comment`.
///
/// A file that is not JSON at all is the repository's too — whatever put it there, it was
/// not this command. Absent is not owned: there is nothing to protect.
fn owned_by_repo(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return path.exists();
    };
    let marked = serde_json::from_str::<Value>(&text)
        .ok()
        .and_then(|v| {
            v.get("$comment")
                .and_then(Value::as_str)
                .map(str::to_string)
        })
        .is_some_and(|c| c.starts_with(MARKER_PREFIX));
    !marked
}

fn refusal(owned: &[String]) -> String {
    let count = match owned.len() {
        1 => "a file".to_string(),
        n => format!("{n} files"),
    };
    let files: Vec<String> = owned
        .iter()
        .map(|file| format!("  .yidam/schemas/{file}"))
        .collect();
    format!(
        ".yidam/schemas/ holds {count} `yidam schema` did not write:\n{}\n\
         Nothing was written. A schema file without the `yidam schema` marker in its \
         `$comment` is this repository's own.\n\
         \n\
         If an earlier yidam release wrote them, before it marked its output:\n\
           yidam schema --force\n\
         If this repository compiles its own schemas, this refusal is right: declare \
         `[schema] owner = \"repository\"` in .yidam/config.toml, and `yidam schema` leaves \
         them alone. `--force` would replace them with the generic ones.",
        files.join("\n")
    )
}

pub fn schema(root: Option<&std::path::Path>, print_settings: bool, force: bool) -> Result<()> {
    let root = resolve_root(root)?;

    if print_settings {
        crate::paths::corpus_is_optional();
        // Read leniently: printing a mapping must not fail over an unrelated config error.
        let (settings, unknown) = settings_mapping(&root, repository_owns(&root));
        println!("{}", serde_json::to_string_pretty(&settings)?);
        if !unknown.is_empty() {
            crate::stderr::log_line!(
                "not mapped — yidam does not know which files these validate: {}",
                unknown
                    .iter()
                    .map(|f| format!(".yidam/schemas/{f}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
        return Ok(());
    }

    // After the `--settings` branch, not before it. That branch prints an editor mapping and
    // writes nothing, so it is legitimate outside a repository — gating the whole command
    // would refuse a use that has no corpus to refuse over.
    //
    // The writing branch has to be gated, and of everything that skipped this it was the worst
    // case: run in a directory that is not a corpus it created `.yidam/schemas/*`, which means
    // it *manufactured the `.yidam/` directory* every gate tests for. One wrong-directory run
    // and every check afterwards passes over a corpus that does not exist.
    crate::paths::require_yidam_repo(&root)?;

    // Loaded strictly here, so an `owner` that is neither value fails the run and names both.
    let owns = crate::config::Config::at(&root).strict()?.schema.owner
        == crate::config::SchemaOwner::Repository;

    // A declared owner is the one fact the marker refusal could not know, so no flag
    // overrides it: to regenerate the generic set, a repository removes the declaration.
    if owns {
        if force {
            anyhow::bail!(
                "`[schema] owner = \"repository\"` in .yidam/config.toml: .yidam/schemas/ is \
                 this repository's own, and --force does not override a declared owner. \
                 Nothing was written. To write the generic schemas, remove the declaration."
            );
        }
        println!(
            ".yidam/schemas/ is this repository's own, per `[schema] owner = \"repository\"` \
             in .yidam/config.toml. Nothing was written."
        );
        return Ok(());
    }

    let dir = schemas_dir(&root);
    let (compiled, unreadable) = compiled_classes(&root);
    let targets: Vec<(String, String, Value)> = all()
        .into_iter()
        .map(|(f, g, mut b)| {
            if f == "corpus-node.json" {
                with_link_qualifiers(&mut b, &root);
            }
            (f.to_string(), g.to_string(), b)
        })
        .chain(compiled)
        .collect();

    // Before the first write, over every target at once. A refusal that arrived at the
    // second file would leave the first replaced — the failure the check exists to prevent,
    // just smaller. Only the targets are examined: a file the repository keeps beside them
    // under a name this command never writes is not this command's business.
    if !force {
        let owned: Vec<String> = targets
            .iter()
            .map(|(file, _, _)| file.clone())
            .filter(|file| owned_by_repo(&dir.join(file)))
            .collect();
        if !owned.is_empty() {
            anyhow::bail!("{}", refusal(&owned));
        }
    }

    std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;

    let mut wrote_a_class = false;
    for (file, glob, body) in targets {
        let path = dir.join(&file);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .with_context(|| format!("creating {}", parent.display()))?;
        }
        wrote_a_class |= file.starts_with("class/");
        let text = render(body)?;
        std::fs::write(&path, text).with_context(|| format!("writing {}", path.display()))?;
        println!("wrote .yidam/schemas/{file}  ({glob})");
    }

    // On stderr and after the writes, so every readable class is still compiled. A schema
    // an earlier run wrote for the class is left as it was, and `lint` fails on the file.
    for u in &unreadable {
        crate::stderr::log_line!(
            "not compiled — {} does not parse ({}); `yidam lint` reports it as malformed-yaml. \
             .yidam/schemas/{} was not written.",
            u.rel,
            u.reason,
            u.file
        );
    }

    if !wrote_a_class && unreadable.is_empty() {
        println!();
        println!("no .ont.yml files found — no per-class schemas to compile");
    }

    println!();
    println!("To validate while typing, add to .vscode/settings.json:");
    println!("  yidam schema --settings");
    Ok(())
}

/// `yidam schema`'s arguments (#1629).
#[derive(clap::Args, Debug)]
pub struct SchemaArgs {
    #[command(flatten)]
    root: crate::cmd::RootArg,
    /// Print the editor `yaml.schemas` mapping instead of writing schema files
    #[arg(long)]
    settings: bool,
    /// Replace a schema file `yidam schema` did not write, rather than refusing the run.
    /// For files an earlier release wrote before it marked its output; a repository
    /// that compiles its own schemas into .yidam/schemas/ should not run this at all
    #[arg(long, conflicts_with = "settings")]
    force: bool,
}

impl SchemaArgs {
    /// Run `yidam schema` as these arguments ask.
    pub fn run(self) -> Result<()> {
        schema(self.root.as_deref(), self.settings, self.force)
    }
}

#[cfg(test)]
mod args_tests {
    use super::SchemaArgs;
    use clap::Parser;
    use std::path::Path;

    #[derive(Parser)]
    struct Harness {
        #[command(flatten)]
        args: SchemaArgs,
    }

    fn try_parse(argv: &[&str]) -> Result<SchemaArgs, clap::Error> {
        Harness::try_parse_from(std::iter::once("schema").chain(argv.iter().copied()))
            .map(|h| h.args)
    }

    #[test]
    fn nothing_given_writes_the_schemas_here_and_refuses_a_foreign_file() {
        let a = try_parse(&[]).unwrap();
        assert!(a.root.as_deref().is_none());
        assert!(!a.settings);
        assert!(!a.force);
    }

    #[test]
    fn each_flag_lands_in_its_own_field() {
        let a = try_parse(&["--settings", "--root", "elsewhere"]).unwrap();
        assert!(a.settings && !a.force);
        assert_eq!(a.root.as_deref(), Some(Path::new("elsewhere")));
        let a = try_parse(&["--force"]).unwrap();
        assert!(a.force && !a.settings);
    }

    #[test]
    fn printing_the_mapping_and_forcing_a_write_are_refused_together() {
        let e = try_parse(&["--settings", "--force"]).unwrap_err();
        assert_eq!(e.kind(), clap::error::ErrorKind::ArgumentConflict);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The marker is what makes the refusal below decidable, so every written body carries
    /// it — the fixed five and a compiled class alike — and it carries the prefix the reader
    /// looks for. A `MARKER` reworded past its own prefix would disown every file on disk.
    #[test]
    fn every_written_schema_carries_the_marker() {
        assert!(MARKER.starts_with(MARKER_PREFIX));
        for (file, _, body) in all() {
            let stamped = stamp(body);
            let comment = stamped["$comment"].as_str().unwrap_or_default();
            assert!(
                comment.starts_with(MARKER_PREFIX),
                "{file} would be written unmarked, and refused on the next run"
            );
        }
        let class = stamp(yidam_core::ontology::compile_class_schema(
            &yidam_core::ontology::OntologyClass::default(),
        ));
        assert_eq!(class["$comment"], MARKER);
    }

    /// What is the repository's and what is not. A `$comment` of the repository's own is not
    /// the marker: the keyword is anyone's to use, and a generator that writes one for its
    /// own reasons has not thereby handed the file over.
    #[test]
    fn a_file_without_the_marker_is_the_repository_s() {
        let dir = tempfile::tempdir().unwrap();
        let at = |name: &str, text: &str| {
            let p = dir.path().join(name);
            std::fs::write(&p, text).unwrap();
            p
        };
        assert!(!owned_by_repo(&dir.path().join("absent.json")));
        let ours = serde_json::to_string(&stamp(corpus_node_schema())).unwrap();
        assert!(!owned_by_repo(&at("ours.json", &ours)));
        assert!(owned_by_repo(&at("theirs.json", r#"{"title": "theirs"}"#)));
        assert!(owned_by_repo(&at(
            "commented.json",
            r#"{"$comment": "generated by pnpm --dir web schemas"}"#
        )));
        assert!(owned_by_repo(&at(
            "not-json.json",
            "additionalProperties: false"
        )));
    }

    /// A corpus may carry its own fields at the top level of a node or a class.
    ///
    /// These were closed, and nothing that reads either enforced it. A derived repository was
    /// rejected 117 nodes of 117 and 18 classes of 18; a projecting consumer, 199 of 199; and
    /// `class-asserts-purpose` recommends `analytic_note`, which the ontology schema then
    /// called invalid. `catalog-entry.json` was already permissive at the top level — the
    /// other two were the ones out of step with it.
    #[test]
    fn a_corpus_may_carry_its_own_fields() {
        for (file, body) in [
            ("corpus-node", corpus_node_schema()),
            ("corpus-ontology", corpus_ontology_schema()),
            ("catalog-entry", catalog_entry_schema()),
        ] {
            assert_eq!(
                body["additionalProperties"], true,
                "{file} must not reject a field no reader rejects"
            );
        }
    }

    /// What stays closed, and why: these are yidam's own vocabulary rather than a corpus's
    /// data, they carry enums, and no corpus measured violates one. Relaxing them too would
    /// be the same error as closing the top level — a rule set wider than the evidence.
    #[test]
    fn yidam_s_own_shapes_stay_closed() {
        let node = corpus_node_schema();
        assert_eq!(
            node["properties"]["links"]["items"]["additionalProperties"],
            false
        );

        let ont = corpus_ontology_schema();
        for key in ["properties", "edges"] {
            assert_eq!(
                ont["properties"][key]["items"]["additionalProperties"], false,
                "{key}[] is a declared shape, not a place for corpus data"
            );
        }
        assert_eq!(
            ont["properties"]["foundational_type"]["additionalProperties"],
            false
        );
    }

    /// The invariants that make the schema worth wiring into an editor at all. None of them
    /// depends on `additionalProperties`, which is why closing it bought so little: a
    /// misspelled `lable:` still fails, on `required`.
    #[test]
    fn the_checks_that_earn_the_schema_survive() {
        let node = corpus_node_schema();
        assert_eq!(
            node["properties"]["links"]["minItems"], 1,
            "the central invariant"
        );
        let req: Vec<String> = serde_json::from_value(node["required"].clone()).unwrap();
        assert!(
            req.contains(&"label".to_string()),
            "a typo'd key fails here"
        );
        assert_eq!(
            node["properties"]["links"]["items"]["required"],
            serde_json::json!(["target", "relationship"])
        );
    }

    #[test]
    fn every_schema_is_valid_json_schema_draft_2020_12() {
        for (file, _, body) in all() {
            assert_eq!(
                body["$schema"], "https://json-schema.org/draft/2020-12/schema",
                "{file}"
            );
            assert!(body["title"].is_string(), "{file} needs a title");
            assert_eq!(body["type"], "object", "{file}");
        }
    }

    #[test]
    fn a_node_must_declare_at_least_one_link() {
        // The corpus's central invariant. If this drifts, the editor stops enforcing the
        // one rule that keeps the graph connected.
        assert_eq!(corpus_node_schema()["properties"]["links"]["minItems"], 1);
    }

    /// A declaration the gate reads must also be one the published schema accepts. The
    /// universal file's top level is closed, so a `prose:` nobody added here would be
    /// underlined in the editor while the build read it — the drift this file is commented
    /// against, arriving from the direction nobody watches.
    #[test]
    fn both_schemas_accept_the_prose_declaration_the_gate_reads() {
        let class: Value = yidam_core::yaml::from_str(
            "class: finding\nlabel: Finding\ndescription: A thing asserted.\nprose: [summary, findings]\n",
        )
        .unwrap();
        let validator = jsonschema::validator_for(&corpus_ontology_schema()).unwrap();
        assert!(
            validator.validate(&class).is_ok(),
            "a class declaring `prose:` must validate: {:?}",
            validator
                .iter_errors(&class)
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
        );

        let universal: Value = yidam_core::yaml::from_str("prose: [summary]\n").unwrap();
        let validator = jsonschema::validator_for(&corpus_universal_schema()).unwrap();
        assert!(
            validator.validate(&universal).is_ok(),
            "a universal file declaring `prose:` must validate: {:?}",
            validator
                .iter_errors(&universal)
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
        );
    }

    /// The schema and the parse agree about `interval:` in both directions: what the gate
    /// reads validates, and what `Class::parse` reads as malformed is underlined — a misspelled
    /// `exclusive:` and a declaration with no `end` (#1201).
    #[test]
    fn the_schema_accepts_the_interval_the_gate_reads_and_refuses_what_it_cannot() {
        let validator = jsonschema::validator_for(&corpus_ontology_schema()).unwrap();
        let class = |interval: &str| -> Value {
            yidam_core::yaml::from_str(&format!(
                "class: tenure\nlabel: Tenure\ndescription: A holding.\ninterval:\n{interval}"
            ))
            .unwrap()
        };
        let good = class("  start: began\n  end: ended\n  exclusive_over: of-office\n");
        assert!(validator.validate(&good).is_ok());
        let seated =
            class("  start: began\n  end: ended\n  exclusive_over: of-office\n  capacity: seats\n");
        assert!(validator.validate(&seated).is_ok());
        let complete = class(
            "  start: began\n  end: ended\n  exclusive_over: of-office\n  complete: line_complete\n",
        );
        assert!(validator.validate(&complete).is_ok());
        for bad in [
            "  start: began\n",
            "  start: began\n  end: ended\n  exclusive: of-office\n",
        ] {
            assert!(validator.validate(&class(bad)).is_err(), "{bad}");
        }
    }

    /// And a node keeping its prose in a declared field validates without a `description`.
    #[test]
    fn a_node_validates_with_prose_in_a_declared_field_and_no_description() {
        let node: Value = yidam_core::yaml::from_str(
            "class: finding\nlabel: L\nsummary: It says this.\nlinks:\n  - target: ../finding.ont.yml\n    relationship: instance-of\n",
        )
        .unwrap();
        let validator = jsonschema::validator_for(&corpus_node_schema()).unwrap();
        assert!(
            validator.validate(&node).is_ok(),
            "{:?}",
            validator
                .iter_errors(&node)
                .map(|e| e.to_string())
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn a_node_requires_class_label_and_links() {
        let req = corpus_node_schema()["required"].clone();
        let req: Vec<String> = serde_json::from_value(req).unwrap();
        for field in ["class", "label", "links"] {
            assert!(req.contains(&field.to_string()), "{field} must be required");
        }
    }

    /// The schema may not be stricter than the gate. `missing-description` asks for prose in
    /// any declared field, so a corpus that declares `summary` and writes it has satisfied
    /// the check — and a schema demanding `description` by name would reject the node anyway,
    /// in the editor, where the disagreement is least visible.
    #[test]
    fn a_node_does_not_have_to_carry_description_by_name() {
        let req = corpus_node_schema()["required"].clone();
        let req: Vec<String> = serde_json::from_value(req).unwrap();
        assert!(
            !req.contains(&"description".to_string()),
            "the gate accepts prose in any declared field; the schema must too"
        );
    }

    #[test]
    fn location_kinds_come_from_the_same_constant_the_lint_uses() {
        let kinds = catalog_entry_schema()["properties"]["location"]["items"]["properties"]["kind"]
            ["enum"]
            .clone();
        let kinds: Vec<String> = serde_json::from_value(kinds).unwrap();
        assert_eq!(kinds, crate::parse::CATALOG_LOCATION_KINDS);
    }

    /// The editor and `catalog-type-unknown` read one list, so neither can offer a word the
    /// other refuses.
    #[test]
    fn catalog_types_come_from_the_same_constant_the_lint_uses() {
        let types = catalog_entry_schema()["properties"]["type"]["enum"].clone();
        let types: Vec<String> = serde_json::from_value(types).unwrap();
        assert_eq!(types, crate::parse::CATALOG_TYPES);
    }

    #[test]
    fn editor_settings_map_only_what_yaml_language_server_can_apply() {
        let s = editor_settings();
        let m = s["yaml.schemas"].as_object().unwrap();
        assert_eq!(
            m.len(),
            4,
            "catalog frontmatter lives in .md and is not mapped"
        );
        for f in [
            "corpus-node.json",
            "corpus-ontology.json",
            // The corpus-level property declarations. Mapped for the reason the file
            // exists at all: the gate drops a `pattern:` it cannot compile and reports the
            // property instead, so the editor is the only thing that can say the pattern
            // is the problem.
            "corpus-universal.json",
        ] {
            assert!(
                m.contains_key(&format!("./.yidam/schemas/{f}")),
                "{f} should be mapped"
            );
        }
    }

    /// The requirement is the mechanism: a region with no addressee is a request for
    /// silence, and the editor should say so while it is being typed.
    #[test]
    fn every_authorship_kind_requires_the_field_that_names_who_can_act() {
        let s = authorship_schema();
        for (kind, field) in [
            ("generated", "by"),
            ("imported", "from"),
            ("excluded", "why"),
        ] {
            let items = &s["properties"][kind]["items"];
            let req: Vec<String> = serde_json::from_value(items["required"].clone()).unwrap();
            assert_eq!(req, vec!["path".to_string(), field.to_string()], "{kind}");
            assert_eq!(items["additionalProperties"], false, "{kind}");
        }
    }

    #[test]
    fn schemas_are_written_where_the_editor_mapping_points() {
        let tmp = tempfile::TempDir::new().unwrap();
        let dir = schemas_dir(tmp.path());
        std::fs::create_dir_all(&dir).unwrap();
        for (file, _, body) in all() {
            std::fs::write(dir.join(file), serde_json::to_string(&body).unwrap()).unwrap();
        }
        let settings = editor_settings();
        for key in settings["yaml.schemas"].as_object().unwrap().keys() {
            let rel = key.trim_start_matches("./");
            assert!(
                tmp.path().join(rel).exists(),
                "{key} is mapped but not emitted"
            );
        }
    }

    /// The stem names the compiled schema over a `class:` field, and a class file that does
    /// not parse compiles to nothing rather than to an open schema (#1636).
    #[test]
    fn a_class_compiles_under_its_stem_and_an_unreadable_one_does_not_compile() {
        let tmp = tempfile::TempDir::new().unwrap();
        let corpus = crate::paths::yidam_corpus_dir(tmp.path());
        std::fs::create_dir_all(&corpus).unwrap();
        std::fs::write(corpus.join("gage.ont.yml"), "class: station\nlabel: Gage\n").unwrap();
        std::fs::write(
            corpus.join("reach.ont.yml"),
            "label: \"unclosed\nedges: []\n",
        )
        .unwrap();

        let (compiled, unreadable) = compiled_classes(tmp.path());
        let files: Vec<&str> = compiled.iter().map(|(f, _, _)| f.as_str()).collect();
        assert_eq!(files, ["class/gage.json"]);
        assert_eq!(compiled[0].1, ".yidam/corpus/gage/*.yml");
        assert_eq!(compiled[0].2["properties"]["class"]["const"], "gage");

        assert_eq!(unreadable.len(), 1);
        assert_eq!(unreadable[0].file, "class/reach.json");
        assert!(
            unreadable[0].rel.ends_with("reach.ont.yml"),
            "{}",
            unreadable[0].rel
        );
        assert!(!unreadable[0].reason.is_empty());

        // The editor mapping knows the unreadable file and maps nothing to it.
        let (settings, _) = settings_mapping(tmp.path(), false);
        let mapped = settings["yaml.schemas"].as_object().unwrap();
        assert!(mapped.contains_key("./.yidam/schemas/class/gage.json"));
        assert!(!mapped.contains_key("./.yidam/schemas/class/reach.json"));
    }
}
