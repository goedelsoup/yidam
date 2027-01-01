# Prelude SDKs

Three language bindings for the yidam model, a shared formal specification, and a
cross-language parity harness. Each binding reads the same corpus node, the same ontology
class, the same commit message and the same marker block, and answers the same way.

This page names only what the SDKs have. Every module, function and dependency below is in
the source tree or in a manifest. The function table in
[the parity surface](#the-parity-surface) is held to `mise.toml` and to
`parity/fixtures/` by a test, so it cannot list a function the harness does not run.

---

## Three SDKs, one surface

The SDKs are peers. Each implements the same parity surface and passes the same fixtures.
None of them reads a git repository, queries an index, assembles an agent context or serves
MCP. Those live in the `yidam` CLI (`yidam/cli`), which depends on the Rust crate.

The SDKs model the yidam layer, and the step contract `yidam run` hands a step is part of it. They
are not a toolkit for building calculators, connectors or source packs. A calculator reads the
contract through the prelude kit, which it lists in `reads`, and not through an SDK (RFC-0056 §2.4).

**Rust** is the reference. The `yidam` CLI imports `yidam-core` for its parsers. When another
SDK disagrees with it on a fixture, the other SDK is wrong.

**TypeScript** (`@yidam/core`) and **Python** (`yidam-core`) are independent implementations
of the same functions. They exist so that a consumer in either language reads a node, a
marker block or a reference the way the CLI does, with no subprocess. Neither is published.
The parity harness in this repository is the only consumer of the TypeScript package, and
the Python package is installed from this tree. See `VERSIONING.md`, Layer 2.

The type model and the parity surface are shared. Names follow each language: snake_case in
Rust and Python, camelCase in TypeScript, and `cls` for `class` in Python.

---

## Directory structure

```
yidam/sdks/
  README.md               ← this document
  spec/                   ← formal specifications (Dafny, LEAN 4)
    fixtures.py           ← generate executable Dafny examples
    link_examples.py      ← corpus inputs for CLI comparisons
    links.dfy             ← lexical link resolution and acyclic orders
    migration.dfy         ← node renames and relative reference rewrites
    graph.dfy             ← marker and commit models, update_regen correctness
    sangha.dfy            ← resolution soundness (Articles III and V)
    Core.lean             ← corpus structure and admissible resolution events
    Events.lean           ← exploratory node events and provenance
    Projection.lean       ← insertion, composition and rename proofs
    Resolution.lean       ← collective resolution and checked examples
    ResolutionFixtures.lean ← evaluate structural scope for Git settlements
    lakefile.lean         ← the Lake package `lake build Yidam` compiles
    lean-toolchain        ← elan's pin, and the only one
  parity/                 ← cross-language fixtures
    dafny.json            ← outputs of spec/fixtures.py for the SDKs and CLI
    resolutions.json      ← settlement trees and Lean expectations
    check_links.py        ← compare graph, lint and rename results with Dafny
    fixtures/             ← one directory per function, one TOML file per case
    mcp/                  ← the MCP tool contract (see parity/mcp/README.md)
    README.md             ← the parity contract and how to add cases
  conformance/            ← what a producer that never builds yidam writes against
  rust/                   ← Rust SDK (crate: yidam-core)
  typescript/             ← TypeScript SDK (package: @yidam/core)
  python/                 ← Python SDK (package: yidam-core)
```

---

## Modules

All three SDKs share these ten modules. The Rust crate has three more, named below the table.

| Module | What it holds |
|---|---|
| `alias` | `Alias`, `AliasKind`; the other names a node or class declares, each as written (RFC-0076) |
| `corpus` | `CorpusInstance`, `CorpusLink`, `ExternalCitation`, `Refusal`, `NotRefusal`, `Withheld`; `parse_instance` and the JSON form |
| `embed` | `EmbedFields`; the text a node is embedded as, and its split into passages |
| `findings` | `CONTAINER`; `mask_findings`, a node's text with its finding records blanked, every index kept (#2378) |
| `git` | `CommitKind`, `CommitEvent`; commit classification and the verb vocabulary |
| `markers` | `Marker`, `MalformedBlock`, `Fault`, `RegenSpan`, `Scan`; marker parsing, `update_regen`, and `update_node_regen` for a node file |
| `ontology` | `OntologyClass`, `OntologyProperty`, `OntologyEdge`, `OntologyMetric`, `ClassParseError`; `parse_class`, `source_classes`, `compile_class_schema`, `is_acyclic_group` |
| `prose` | `ALWAYS`; what a node says, given the keys its class declared |
| `step` | `StepContract`, `MissingName`, the six contract names; `read_step_contract` over a caller's lookup |
| `uri` | `Kind`, `Reference`; the reference grammar of RFC-0032 |

The TypeScript `exports` map lists these ten as `@yidam/core/<module>`, and `.` re-exports
all of them. The Rust crate declares them as `pub mod` in `src/lib.rs`, and the Python
package imports them in `yidam_core/__init__.py`.

The Rust crate also declares `frontmatter` (where a header's fences are), `markdown` (the code
mask) and `yaml` (the YAML reader), because the CLI reads through them and must not hold a second
copy. The other two SDKs keep private copies of the first two, graded through `mask_findings` and
`update_node_regen`, and read YAML through a library.

**`yaml` and `frontmatter` are outside the crate's version promise.** They are the CLI's own
library, in the crate because the CLI's publish to crates.io needs them there. Since
`yidam-core` 0.27.0 both are `#[doc(hidden)]`: docs.rs does not list them, the semver check
does not read them, and any release may change or remove what they hold. `markdown` is still
checked. See `VERSIONING.md`, Layer 2.

---

## The canonical type model

These types are the shared vocabulary. Each SDK expresses them in its own idiom (structs,
interfaces, dataclasses), but the semantics are the same. The parity fixtures verify that
parsers and serializers produce identical values across all three.

### Corpus types

A node is a YAML document, `.yidam/corpus/<class>/<name>.yml`. It is what the CLI walks and
what the reports count. There is no Markdown node type: #714 retired one that three SDKs
agreed about exactly and no product called.

```
CorpusInstance
  class       : string?          — as the node declares it, never derived from its directory
  label       : string?
  description : string?          — the prose field the model has always named
  properties  : map?             — the fields the class declares, as the instance wrote them.
                                   Untyped here because the ontology is the type
  links       : CorpusLink[]?    — outbound edges only. `null` is "said nothing"; `[]` is
                                   "declared none", and they are different answers
  cites       : Citation[]?      — RFC-0019 claims on a dependency's nodes. Beside `links`
                                   and never inside it: a foreign node is not an edge target
  references  : string[]?        — references to things that are not nodes, as strings in the
                                   grammar of `parse_reference`. An unreadable entry is kept
  refuses     : Refusal[]?       — RFC-0045: what the node's prose declines to conclude,
                                   each {span, inference?} quoted from that prose
  not_refusals: NotRefusal[]?    — RFC-0057: each paragraph a person ruled is not a
                                   refusal, as {span}, so a proposer does not flag it again
  withholds   : Withheld[]?      — #2052: each relationship its class authors that the node
                                   leaves unwritten, as {relationship, span}, the span its reason
  extra       : map              — every other top-level key, KEPT. Corpora coin prose keys
                                   (`summary`, `findings`), and dropping them made one
                                   corpus measure 21 lines where it had written 118

CorpusLink
  target       : string?
  relationship : string?
  claim_tag    : any?            — a standing, or a list of them. Carried, not interpreted
  source       : string?

Citation (ExternalCitation)
  package, node, commit, tag, span : string?
```

Values inside `properties` and `extra` are the corpus's own. A YAML timestamp resolves to a
string carrying its source spelling. How any other non-string scalar resolves is outside the
contract, and `parity/README.md` records the measurements that put it there.

### Ontology types

The typed accessor for a class definition. A consumer reads this rather than reaching into
`.ont.yml` and guessing at field names, which is how a mirror of a schema drifts from the
schema.

```
OntologyClass
  name        : string             — the class; the filename's stem when the file does not say
  label       : string
  description : string
  properties  : OntologyProperty[]
  edges       : OntologyEdge[]
  metrics     : OntologyMetric[]   — RFC-0071: named aggregates over the class's instances

source_classes(classes) : set of class names
                                   — a free function, not a method: which classes are source
                                     classes is a property of the whole ontology, because an
                                     inbound relationship may be declared from either end.
                                     A class declaring NO edges is never one — it has said
                                     nothing. A self-edge does not make a class pointed at.

OntologyProperty
  name        : string
  type        : string             — string | text | date | number | ref | claim | quotation
                                     | list, or a type this corpus coined, which is carried
                                     through unconstrained. A quotation is {of, span, sha256?},
                                     or a non-empty list of them. A list is a non-empty array
  description : string
  required    : boolean            — must every instance carry it? absent means false
  unit        : string             — what a number is written in; empty is dimensionless.
                                     A fact about the column, declared once, so an ordering
                                     never compares across units. Published as x-yidam-unit
  values      : string[]           — the closed set a string may hold; empty is unbounded.
                                     Declaring it closes it: the gate reports a value outside
                                     it, and the schema carries it as enum, a constraint
  items       : string             — on a list: the scalar type every item has, one of
                                     string | text | ref | date | number | claim. The
                                     list's values and unit apply to each item
  fields      : OntologyProperty[] — on a list: the record every item is, closed against
                                     keys it does not name. Exclusive with items; both, or
                                     a field typed list or quotation, compiles to true

OntologyEdge
  relationship : string
  target       : string            — the class at the OTHER end, whichever end authors it
  direction    : string            — out | in
  description  : string
  cardinality  : string            — RFC-0072: one | zero-or-one | one-or-more | many, as
                                     written; empty when the edge does not say
  acyclic      : bool              — RFC-0089: true when the edge writes `acyclic: true` or
                                     names an acyclic group
  acyclic_group: string            — #2382: the group `acyclic: <group>` names, a slug other
                                     than true and false; empty for `true` or nothing

OntologyMetric
  name        : string             — never empty: an entry without one is not a metric
  aggregate   : string             — count | sum | avg | min | max, as written
  over        : string             — the property aggregated; empty for a count
  by          : string             — the property instances are grouped by; empty for one
                                     value over the whole class
  description : string
```

`parse_class(name, content)` reads one `.ont.yml` into an `OntologyClass`. `name` is the
file's stem, and it names the class: a `class:` field inside the document is not read. A
document that does not parse, or whose top level is not a mapping, is refused with a
`ClassParseError` rather than read as an empty class. An empty document declares nothing.
A top-level key of the wrong shape reads as absent, and the rest of the class is kept.
`compile_class_schema` turns one into a JSON Schema for its instances. It is deliberately
**no stricter than `yidam lint`**: declared properties are typed, and listed as `required`
for exactly those the class declared `required: true` — the same declaration
`missing-property` gates on, so the schema and the gate cannot come apart. The property bag
is closed only when the class declared any, matching `undeclared-property`, which does gate.
`links[].relationship` is not constrained at all: the gate licenses a relationship only for
edges landing on another instance, and JSON Schema cannot resolve a path. The declared
relationships are published as `x-yidam-edges` for completion instead of as a rule, each
with its `cardinality` when the edge declares one and its `acyclic` when it declares that:
the group it names, or `true`.
The metrics are published beside them as `x-yidam-metrics`, `name`, `aggregate`, `over` and
`by` each, and omitted when there are none.
Neither is a constraint. The reader keeps a metric as written: whether its aggregate is one of
the five, or its `over` is a declared property, is `lint`'s to say.

A consumer that rejected what the gate accepts would fail somebody's build on a file that
looked fine everywhere else. That is the failure RFC-0002 documents at the node-model layer
and RFC-0005 at the MCP layer. The rule about silence lives in the compiler and not in each
of the three consumers.

### Commit types

```
CommitEvent
  hash        : string
  kind        : CommitKind       — Epistemic | Operational
  verb        : string           — the text before the first ": " in the first line
  subject     : string           — the text after it
  context     : string?          — always null today; no SDK splits a tail off the subject
```

`classify_commit` is total. A verb in the operational set is `Operational`. Every other verb,
and a message with no `: `, is `Epistemic`. The operational verbs are the
`OPERATIONAL_VERBS` constant in each SDK, and the recognised epistemic verbs are
`EPISTEMIC_VERBS`. The Dafny examples check classification and recognition for every
verb in the model and selected unknowns. They cannot exclude additional SDK-only
verbs. `is_recognized_verb` checks membership in either set.

### Marker types

```
Marker  =  Template { instruction }  |  Regen { command, content }

Scan
  markers   : Marker[]             — what parse_markers returns
  malformed : MalformedBlock[]     — blocks whose extent the scan could not read as meant
  regen     : RegenSpan[]          — where each well-formed block sits

MalformedBlock { command, line, fault, swallowed_lines, swallowed_markers }
Fault = OpenArrowMissing | CloseTagMissing | ClosedOnAnothersTag
```

`RegenSpan` carries offsets into the text: bytes in Rust, UTF-16 code units in TypeScript,
code points in Python. The Dafny examples compare positions after converting them to
code points in the original text. See RFC-0043.

### Reference types

```
Reference
  corpus   : string?
  kind     : Kind                — node | crate | catalog | skill | decision | issue
  path     : string              — `<class>/<name>` for a node, one segment for the rest
  rev      : string?
  fragment : string?
```

`Reference` is RFC-0032's `yidam://<corpus>/<kind>/<path>[@<rev>][#<property>]`.

---

## The parity surface

These functions are the parity contract: the operations all three SDKs implement
identically, as verified by the fixture harness. The list is the `functions=` line of the
`parity-check` task in `mise.toml`. `parity/fixtures/<function>/` holds the cases for each.
The gate `yidam/cli/tests/gates/parity_implementations.rs` fails when this table, that line
and that directory disagree. Signatures are in Rust form.

| Function | Signature and contract |
|---|---|
| `parse_instance` | `(text: &str) -> CorpusInstance`. Parse a corpus node from its YAML source text. Every top-level key the model does not name is kept in `extra`. Unreadable YAML is the empty instance, not an error, so one bad file cannot take a corpus's report down. There is no path argument: deriving a node's kind from its directory is the Markdown model's move, and RFC-0002 rejected it by name. |
| `classify_commit` | `(hash: &str, message: &str) -> CommitEvent`. Split the first line of a message at `: ` into verb and subject, and set the kind from the verb. Unknown verbs are `Epistemic`. |
| `is_recognized_verb` | `(verb: &str) -> bool`. Whether a leading commit verb is in the closed vocabulary, the operational and epistemic sets together. |
| `parse_markers` | `(text: &str) -> Vec<Marker>`. Every TEMPLATE marker and every REGEN block, in document order. A REGEN block may stand on its own lines or sit inside one. `scan_markers` is this plus the extent of each well-formed block and the list of malformed ones. |
| `update_regen` | `(text: &str, command: &str, new_content: &str) -> String`. Replace the body of every REGEN block whose command is exactly `command`. It is defined over `scan_markers`' extents, so the writer and the reader cannot disagree about where a block is. All other text is unchanged. It is idempotent. Empty content clears the body. |
| `mask_findings` | `(text: &str) -> Cow<str>`. The text with its top-level `yidam:` block — the finding records `propose` and `doubt` write — blanked to spaces, line endings kept, in a node or in a catalog entry's frontmatter. A whole-text reader of a node reads this, because a record's `detail` is not something the node says (#2378). Each index unit of the block becomes one space, so an index into the result is one into the text: a byte in Rust, a code point in Python, a UTF-16 unit in TypeScript. |
| `update_node_regen` | `(text: &str, command: &str, new_content: &str) -> String`. `update_regen` for a node file. Only inline blocks whose close tag is on their line are written, read through `mask_findings` and the code mask, so a block a record quotes, one shown in a code span and a line-shaped one are left as text. A value holding a newline writes nothing. |
| `compile_class_schema` | `(class: &OntologyClass) -> Value`. Compile a parsed class definition into the JSON Schema its instances validate against. An empty `required` is omitted. |
| `parse_reference` | `(input: &str) -> Option<Reference>`. Parse the reference grammar, its relative forms and its legacy spellings. Total: `None` only for input that names no thing at all. |
| `render_reference` | `(r: &Reference) -> String`. Render a `Reference` back to a string. The only place an identifier is built. |
| `reference_conforms` | `(r: &Reference) -> bool`. Whether every segment is a slug, so it needs no escaping in any rendering, and whether its fragment names something for its kind. |
| `compose_embed_text` | `(inst: &CorpusInstance, fields: &EmbedFields) -> String`. Compose the one string a node is embedded as, from the node and the four field lists its class declared: `prose_keys`, `prose_properties`, `retrievable_properties`, `alias_properties`. The node's other names follow the label as `(also <names>)` (RFC-0076). |
| `split_passages` | `(label: &str, text: &str, max_chars: usize) -> Vec<String>`. Split a composed embed text into passages no longer than a character budget, each led by the node's label (RFC-0060). `PASSAGE_MAX_CHARS` is the shipped budget. |
| `read_aliases` | `(inst: &CorpusInstance, alias_properties: &[String]) -> Vec<Alias>`. The node's other names: its own `aliases:`, then the values of the properties its class names in `alias_properties:`, each as written (RFC-0076). An entry that cannot be read is dropped. Duplicates and an alias equal to the label are kept for the caller to judge. |
| `read_step_contract` | `(lookup: impl Fn(&str) -> Option<String>) -> Result<StepContract, MissingName>`. The step contract `yidam run` hands a step, read through the caller's lookup rather than the process environment. The first of `YIDAM_IN`, `YIDAM_OUT`, `YIDAM_STEP` and `YIDAM_INPUT_COMMIT` that is unset or blank is refused, in the prelude kit's words. A blank `YIDAM_GRAPH` or `YIDAM_TABLES` is absent. Values are kept as set. |

Each fixture is a TOML file pairing one of these functions with an input and its canonical
output. Each SDK's test suite loads every fixture directory and compares its own answer.
Rust is the reference; TypeScript and Python must match it.

The `embed` and `prose` modules also export `of` (`embedOf` and `proseOf` in TypeScript) and
`text` (`proseText`). They are the parts `compose_embed_text` is built from. They are not
parity functions, and `compose_embed_text` is what the fixtures grade.

---

## Formal specification

Some invariants are worth proving rather than testing. `mise run verify` checks them. It
uses Python 3 and `lake` (through elan). Mise provisions Dafny for this task.

**The specs' `CorpusNode` is historical.** `graph.dfy` and `Core.lean` define it as a path, a title,
a list of claims and a list of links. That is the Markdown node model, which the SDKs no longer have
(RFC-0002). A node in the code is the YAML `CorpusInstance`. The theorems over `CorpusNode` hold of
the old model, and say nothing about `CorpusInstance`. The marker, commit and resolution models do
not use it.

### Dafny (`spec/graph.dfy`, `spec/links.dfy`, `spec/migration.dfy`, `spec/sangha.dfy`)

`graph.dfy` models `scan_markers`, `parse_markers`, `update_regen` and the commit
classifier, and proves properties of the models. The proofs cover the models.
[Executable examples](parity/README.md#executable-dafny-examples) check the three
SDKs against those models on specific inputs. `mise run verify` checks that
`parity/dafny.json` still matches the output of `spec/fixtures.py`. The SDK suites
read that file during `mise run parity` without invoking a prover.

- **`UpdateRegenSpec`.** Everything outside the bodies of the blocks named `command` is
  unchanged. Every such block holds exactly `new_content`. The scan of the result reads the
  same blocks in the same order. A second call with the same content changes nothing. It
  requires that `new_content` does not contain the close tag, because one that does ends the
  section early. `ContentThatSpellsATagIsNotABlock` is the document that separates a count of
  open tags from a count of blocks the scan reads.
  `ClearingASectionLeavesNoBlankLine` pins the empty-content case.
- **`ParseMarkersSound`.** Every marker `parse_markers` returns is opened by some line of the
  source. The parser cannot invent one.
- **`ParseMarkersIsNotComplete`.** The converse is false. A REGEN block missing its close tag
  swallows every marker below it. `scan_markers` reports such a block in `malformed`, and
  `TheSwallowedBlockIsReported` and `ABlockThatClosesOnAnothersTagIsReported` prove the report
  of the model. `parse_markers` keeps its signature: the marker sequence is the frozen
  contract.
- **`ClassifyCommitTotal`.** Every verb maps to `Epistemic` or `Operational`. Unknown verbs
  map to `Epistemic` (`EpistemicIsDefault`).
- **Line reading.** The scan reads a line at a time. `ACloseTagMustStandAlone` and
  `AnOpenTagMidSentenceIsProse` pin where a block can start and end, and
  `TheSubstringFormOfGroundingIsFalse` records that a marker's command is read after trimming,
  not as a raw substring.

**Instance links and orders.** The historical `YidamGraph.ValidCorpus` tests
raw target membership. Use `YidamLinks.ValidCorpus` in [links.dfy](spec/links.dfy)
for the relative-path version of that contract. It requires each instance to
write a link and each target to be a local instance or an HTTP(S) reference.
It does not model the CLI's filesystem check for other existing files.

- `Resolve` joins the target to the referring file's directory. `CanonicalFixed`
  and `NormalizeIdempotent` prove that canonical component sequences stay fixed
  and a second normalization changes nothing. `LocalStaysInScope` requires every
  local result to be canonical, strictly below the corpus root and in the node set.
- `OrderOf` places each declared relationship in one order, joining overlapping
  named groups transitively. `ProjectedStep` instantiates Lean's `LinkOrder` rule.
  An edge keeps its written direction when the source class declares it acyclic
  going out or the target class declares it acyclic coming in.
- `ClosureExact` equates the computed closure with walks of at least one edge.
  `ProjectedReports` proves every report contains exactly the mutually reachable
  members and every member has a loop. `ProjectedCycleReportedOnce` puts each
  cyclic vertex in exactly one such component per order. This includes self-loops.
  The model uses sets and repeated squaring. The CLI uses Tarjan's algorithm.
  [CLI comparisons](parity/README.md#instance-links-and-cycles) exercise the
  implementation on examples. The proofs apply to the model.

**Node renames.** [migration.dfy](spec/migration.dfy) imports the same
`Resolve` used for orders. `Allowed` requires an existing source and a fresh,
canonical destination below the corpus root. `CollisionFree` proves the move
maps the old node set bijectively onto the new one. The caller supplies the
walked nodes and checks filesystem permissions and non-node collisions.

For canonical referring nodes with local or HTTP(S) targets, `Rewrite` keeps
the original spelling whenever it still reaches the intended target. Otherwise
it climbs to the corpus root and writes the new relative id. `RelativeResolves`
proves this works at arbitrary directory depth. `Unaffected` preserves the
whole link when neither endpoint moves. `ResolvedCorrespondence` preserves the
relationship and maps both endpoints. `ExactImage` proves equality of the
resulting sets of resolved triples, ignoring order and duplicates. The model
excludes dangling targets, escapes, YAML editing and history metadata.
HTTP(S) is external in the model. CLI rename examples use local links only.

`sangha.dfy` models two parts of Article III and claim membership under Article V.
The synthesizer judges which claims conflict. `JudgementsGrounded` requires
distinct claims held by different participating electors. Silence alone creates
no tension.

Each judged pair must have either an open question or a recorded settlement.
Following [protocol step 5](../../sadhana/sangha/PROTOCOL.md), choosing one side
still requires a question. This model represents a settlement by mapping the
pair to a claim that replaces both sides in the evolution. Article V requires
an elector to have held that claim. The synthesizer judges whether it reconciles
the disagreement. Questions and settlements may refer only to judged pairs.

`UnionSynthesis` keeps every claim and opens a question for every supplied pair.
`UnionSynthesisArticleIII` proves exact source membership and coverage of
unresolved tensions. Under `ArticleIII_Hashes`, every participating tip appears
in the sources and every cited hash belongs to a participating position.
`CollectHashesCover` and `CollectHashesSound` prove these two directions for
the union. Order and repetitions do not affect membership.

`InventedSourceFails` rejects any evolution citing a hash that no participant
supplied. `SourceMembershipExamples` rejects an extra hash alongside both
genuine tips and rejects an omitted tip. It accepts reordered, repeated
citations. `EmptyUnionRejectsInventedSource` covers the case with no participants.
Both models take hashes as strings. Neither verifies Git objects or branch history.

`UnionSynthesisArticleV` proves that an elector held each synthesized
claim, comparing exact text. Questions are separate from claims.
`UnionSynthesisIsSound` combines these checks for grounded judgements. `QuestionlessUnionFails` shows
why recording every tip alone is insufficient, and `SilenceNeedsNoQuestion`
covers a claim held by only one of two positions with no conflict judgement.
The model does not check question links or history preservation.
No SDK implements the sangha types.

### Lean 4 (`spec/Core.lean`, `spec/Events.lean`, `spec/Projection.lean`, `spec/Resolution.lean`)

`Core.lean` imports [Resolution.lean](spec/Resolution.lean). Each event in
`ConstitutionBase` carries its own participating positions, settlement parents,
review and evolution. `single_event_iff` identifies the obligation for that event
with `Admissible` on those inputs. `ConstitutionBase.append_iff` proves that two
lists pass together exactly when each passes separately.

In `ParticipationExample`, Ada and Bo supply the trail and map for a survey.
Ada advances to a new tip with a link from the map to the trail. Bo sits out
the update. Both events pass. The update cannot cite Bo’s earlier tip.
The survey cannot substitute Ada’s later tip or borrow its link.
The model takes the supplied positions as given. It checks neither Git ancestry
nor whether one event’s result actually became the next event’s parent.

A review supplies human judgements.
The reviewer assigns the same meaning key to equivalent statements, lists
pairs of conflicting meanings and judges which syntheses reconcile them.
Every tension needs distinct meanings witnessed by different electors.
A settlement must record an approved replacement present in the evolution
and retain neither side. A participating tip must support that replacement.
`TrailExample.parent_only_settlement_rejected` shows why simply carrying a
parent assertion cannot settle a disagreement. Silence and a one-sided choice cannot settle it.

- **Article II.** `admissible_permutation` and `admissible_renaming` prove
  equivalence in both directions under reordering and injective renaming.
  The branch follows its elector. Tip hashes, content and human judgements
  stay fixed. This tests the rule's symmetry. Lean cannot assess human bias.
- **Article III.** The cited hashes must be exactly the participating tips.
  `TrailExample.invented_source_rejected` adds one invented hash to an
  otherwise admissible resolution and proves that it fails.
  `unresolved_question_linked` requires a question node and a reference to it
  from the resolution commit for each unresolved pair. A commit reference
  is separate from a corpus edge.
- **Article V.** An introduced node absent from every tip must be a linked
  question (`introduced_node_is_question`). Its pair gives it a fresh identity.
  For each introduced edge, `edge_witnessed` finds the exact subject,
  relationship and object at one tip with both endpoints. For each assertion
  that cannot be inherited, `standing_bounded` proves that a participating
  tip matches its meaning and the output cannot exceed the highest matching
  standing. The order is
  open, inference, verified. The historical `Implicit` tag has no role here.
- **Article VI.** Only claims can be disputed in this model. All held nodes
  and edges survive. Each uncontested assertion keeps its node, wording and
  standing, even on a disputed tip. `uncontested_position_survives` proves
  this for the whole content of a position with no conflicts.

`union_admissible` proves that union with grounded input can keep every claim
and link every tension as a question. `TrailExample.valid_resolution` takes
a different route. Three electors settle a fee disagreement with a held
claim and leave trail access open. The example lowers the standing of a
paraphrase. The rejection proofs test promotion, invention, omission and
misuse of the question exception.

The model compares committed snapshots by membership. It does not model
Articles I or IV, changes to git history, or later branch divergence.

#### What a resolution introduces

The settlement parents describe what was already present. Participating
`ma/*` tips supply evidence for what the resolution adds. A parent can
establish the prior standing of its own assertion. Its presence alone
contributes no source hash or participating voice.

`ArticleV` and `Admissible` take a final list of `ParentSnapshot` values.
Use one snapshot for a single parent and all immediate parents for a merge.
With no parents (the default), `snapshot_scope_iff` recovers the original
whole-snapshot rule. `snapshot_implies_relative` proves every such admissible
resolution remains admissible for any baseline. The converse fails.

For grounded positions, `scope_iff_inherited_or_witnessed` gives both
directions of the comparison used by the [scope audit](../cli/src/cmd/lint/scope.rs).
An ordinary node or a complete edge already present in any parent is inherited.
Otherwise the node needs a participating position or the question exception,
and the edge needs one complete tip witness. Earlier questions use their corpus
paths as ordinary IDs. A question about a current tension still needs its link.

`SanghaEvolution.claims` lists the full result. `ClaimsWithinScope` requires
each assertion's node in the result and one of two forms of support.

- `InheritedClaim` requires one parent to hold the node and the exact wording
  on that node at the same or a higher standing. Either merge parent can
  supply it. `inherited_standing_bounded` proves this bound whenever no
  participating tip supports the result.
- `TipSupports` requires one participating tip to hold a matching meaning
  at sufficient standing. The reviewer judges meaning. New wording, including
  a paraphrase, and promotions above all matching parents need this evidence.

Article VI still preserves uncontested tip assertions, including their original
wording and standing. The CLI leaves claim comparisons to human review.
The introduction check alone says nothing about deletions or whether every
inherited link still resolves.

In `BaselineExample.inherited_only`, only the second parent holds the map
and its link to the trail. Either merge order passes. Removing that parent
or checking the result as a standalone snapshot fails. Changing `shows` to
`avoids` requires a new witness. A tip holding the new triple and both nodes
suffices. A tip missing the trail cannot borrow it from another tip or parent.
The examples also reject an invented node and an unsupported new map claim.

`BaselineExample.carried_claim` keeps a map assertion in either parent order
and allows a lower standing. `parent_limits` rejects an unsupported promotion,
a paraphrase, a change of node and evidence split across parents.
`tip_supports_revision` accepts a promotion and paraphrase supported by a tip.
`missing_claim_node_rejected` rules out retaining an assertion after deleting its node.

The comparison starts after resolving relative links and applying accepted
rename correspondences separately for each parent. Supply the node and edge
identities the audit can match in the result, including unchanged declarations
whose targets used to dangle. Lean does not infer moves from Git similarity,
read position files, reconstruct settlement history or model missing evidence.
These proofs describe the membership rule on supplied inputs. They do not
verify the Rust implementation.

[Executable settlement examples](parity/README.md#resolution-settlements)
compare the CLI audit with Lean on temporary Git histories. For grounded
positions, `scope_iff_inherited_or_witnessed` splits Article V into
`GraphScope` and `ClaimsWithinScope`. The examples evaluate only `GraphScope`.
Its `CompleteWitness` requires the edge and both endpoints at one tip.
Even when a tip contains a dangling link and grounding fails, we can
still evaluate that structural check directly.

#### Corpus laws and extensions

- **Structure.** `corpus_id` and `corpus_comp` give identity and composition for
  unrestricted `Reachable`. `StructuralLaws` groups total commit classification
  (`classification_is_total`) with acyclicity. `dag_no_nontrivial_cycle` excludes
  a nonempty path back to its start within one declared order, including a self-loop.
  Relationships in one acyclic group share an order (RFC-0089). Separate orders
  can each be acyclic even when their union contains a cycle.
- **Augmentation.** `additive_augmentations_do_not_contradict` preserves existing
  claims and paths and carries the modelled articles forward when new evolutions
  satisfy them. The enlarged graph must pass the order checks again.
  `additivity_does_not_preserve_acyclicity` shows how added nodes can close a cycle.

[Projection.lean](spec/Projection.lean) works on one resolved edge relation at
a time. `projected_path_iff` in Core identifies its positive paths with
`OrderPath` for any fixed `OrderStep`. These laws concern the projected edges.
Inserting a link into an existing node changes that node, so this operation
has a different contract from `AugmentsGraph`.

- `insertion_safe_iff` permits adding a → b to an acyclic order exactly when
  b cannot already reach a. Zero steps count, ruling out a self-loop.
- `safe_separately` adds opposite edges independently to the empty relation.
  Each succeeds alone and their union cycles. `common_order_suffices` proves
  the union safe if every edge in both relations increases in the same
  irreflexive, transitive order.
- `rename_iso` identifies the image under a fresh move with a swap of names.
  `paths_iff`, `reaches_iff`, `cycles_iff` and `acyclic_iff` transport positive
  paths, reflexive reachability, cycles and acyclicity in both directions.

The projection must stay fixed up to the rename. This requires stable order
grouping and the same effective incoming and outgoing coverage on corresponding
endpoints. A class change can alter which edges qualify. Recompute the
projections in that case. Dafny and Lean share the image contract by design.
No checker translates the proof between the two languages.

#### Knowledge events and recoverable history (exploratory)

[Events.lean](spec/Events.lean) asks what can be recovered after the current
graph has changed. In `Example.survey`, Ada records a shallow ford, Bo corrects
it to deep, then Ada retracts the measurement after an instrument recall. The
node remains without a claim. `Example.snapshot_insufficient` reaches exactly
the same graph by recording deep directly and retracting it. Only the first
history can answer who made the correction and what it replaced.

The [commit vocabulary](../prelude/GRAPH.md#commit-vocabulary) classifies an
event. A subject alone cannot establish which parent was read, which claim
changed, the old and new values, the author, or the evidence behind a change.
Inspect the parent and child trees, commit metadata and cited records. The
following are candidate transition rules for a single step. They impose no
new lint requirements. Lean models `establish`, `revise` and both forms of `withdraw`.

| Verb | Required input and precondition | Current effect and record to retain |
| --- | --- | --- |
| `establish` | The path is absent. Supply an initial claim and outgoing links. | Create the node. Retain the authored content and its origin. |
| `revise` | The path, old claim and links match the parent. Supply a different claim. | Replace that claim, keep the links and record the correction and reason. |
| `withdraw` (claim) | The named claim and links match. Specify a different claim or explicitly say none. | Replace or clear the claim slot. Preserve the node and its outgoing links. |
| `withdraw` (node) | The entire prior node matches. Name the replacement path or explicitly say none. | Delete the node and its outgoing links. Retain the deletion record and permit later establishment at the same path. |
| `extract` | Identify a primary source version, locator, output fields and destination. Check the expected destination state. | Write structured values with their source mapping. Keep the extraction as operational provenance. Extraction alone gives no epistemic promotion. |
| `open` | Identify the act. Supply a question and its context, or an elector, starting tip and new position. | Put a question in play on a node, or start a position on the elector's branch. Record the kind and origin. |
| `close` | Identify an outstanding question or position and supply the answer or disposition. | Record the outcome against its opening. A question stays open while its node retains a `?` label or an `[open]` claim. A position needs its own disposition. |

The prototype projects one claim slot and opaque outgoing links per path.
A missing node differs from a node with an empty slot. The graph starts empty.
`current` replays a newest-first list from the oldest entry forward. Replay
alone accepts arbitrary input. `Valid` requires fresh event keys, matching
parent values and a real change at each step. Author and reason are supplied
data. Neither their accuracy nor the truth of a claim follows from replay.

**Two withdrawal effects.** `claim_retraction_keeps_links` covers the claim
sense in the commit vocabulary. `node_withdrawal_removes_path` covers deletion
of a wrong or duplicate node under [Preserve provenance](../prelude/guidelines/agent-conduct.md#preserve-provenance).
The CLI's `yidam propose` drafts only the whole-node form of withdrawal.
The model records a replacement path as metadata. It does not check that
path, repair incoming links or enforce the proposal licensing rules.

`Example.deletion_and_reuse` deletes a populated node and establishes a new
one at the same path with a fresh event key. Both the original establishment
and the deletion remain recoverable, including the old links and the absent
child value. `Example.stale_removal_rejected` shows that matching the claim
alone cannot authorize deletion when the expected links differ.

**Retention assumption.** Keep a complete, immutable, single-parent history,
including payloads and metadata, with stable unique event keys. Adding events
keeps the earlier list as an intact tail. `provenance_recoverable` proves that
lookup by key returns the event and the actual before and after values at its
path. `retained` extends this to any valid continuation, including edits at
that same path. A shallow clone, missing objects or a rewritten lineage may
lack that tail. The proof says nothing about retention of superseded `ma/*`
branches under Article III.

**Independence.** For two events enabled on the same valid history, distinct
paths and distinct keys suffice in this model. `commute` proves both orders
valid, all current lookups equal and the ordered histories different. Event
keys here are logical identifiers. Git commit IDs depend on parents and would
change on reordering. `Example.dependent` shows that a correction can follow
establishment but cannot precede it. If checks read other paths, declarations
or cycle projections, disjoint writes alone no longer justify reordering.
See [the composition example](spec/Projection.lean) for opposite edge additions.

**Implementation checks worth trying.** Use temporary Git histories to compare
parent and child values with explicit event data. Test stale revisions,
both withdrawal forms with and without replacement, and lookup after path reuse. Require
a missing-history diagnostic when an ancestor is unavailable. Test both orders
of independent changes against tree contents and reject an invalid reverse
order. Check extraction source locators and question markers against files
before reporting success. Keep semantic judgements with reviewers.

**Open choices.** How should claim identity survive a split, rename or merge?
Which parent supplies the precondition at a merge, and how should multi-file
commits group events? Can an empty slot be filled again? Where should source
versions, explicit replacements and position dispositions live? Those decisions
precede any general event validator or SDK contract.

---

## Rust SDK (`rust/`)

The reference implementation.

**Crate**: `yidam-core`, published to crates.io because the `yidam` CLI depends on it and
cannot publish until it is there. See `VERSIONING.md`, Layer 2. The crate is a library
(`src/lib.rs`). The `yidam` binary is built from `yidam/cli`.

### API surface

```rust
// yidam_core::corpus
pub struct CorpusInstance { pub class, pub label, pub description, pub properties, pub links,
                            pub cites, pub references, pub refuses, pub not_refusals,
                            pub withholds, pub extra }
pub struct CorpusLink { pub target, pub relationship, pub claim_tag, pub source }
pub struct ExternalCitation { pub package, pub node, pub commit, pub tag, pub span }
pub struct Refusal { pub span, pub inference }
pub struct NotRefusal { pub span }
pub struct Withheld { pub relationship, pub span }
pub fn parse_instance(text: &str) -> CorpusInstance
impl CorpusInstance { pub fn to_json(&self) -> serde_json::Value }

// yidam_core::git
pub enum CommitKind { Epistemic, Operational }
pub struct CommitEvent { pub hash, pub kind, pub verb, pub subject, pub context }
pub const OPERATIONAL_VERBS: &[&str]
pub const EPISTEMIC_VERBS: &[&str]
pub fn classify_commit(hash: &str, message: &str) -> CommitEvent
pub fn is_recognized_verb(verb: &str) -> bool

// yidam_core::markers
pub enum Marker { Template { instruction }, Regen { command, content } }
pub enum Fault { OpenArrowMissing, CloseTagMissing, ClosedOnAnothersTag }
pub struct MalformedBlock { pub command, pub line, pub fault, pub swallowed_lines, pub swallowed_markers }
pub struct RegenSpan { pub command, pub open, pub body, pub close, pub inline }
pub struct Scan { pub markers, pub malformed, pub regen }
pub fn scan_markers(text: &str) -> Scan
pub fn parse_markers(text: &str) -> Vec<Marker>
pub fn update_regen(text: &str, command: &str, new_content: &str) -> String
pub fn node_regen_spans(text: &str) -> Vec<RegenSpan>
pub fn update_node_regen(text: &str, command: &str, new_content: &str) -> String

// yidam_core::findings — a node's finding records, kept out of its prose
pub const CONTAINER: &str = "yidam"
pub fn mask_findings(text: &str) -> Cow<'_, str>

// yidam_core::ontology
pub struct OntologyClass { pub name, pub label, pub description, pub properties, pub edges,
                           pub metrics }
pub struct OntologyProperty { pub name, pub property_type, pub description, pub required,
                              pub unit, pub values, pub items, pub fields }
pub struct OntologyEdge { pub relationship, pub target, pub direction, pub description,
                          pub cardinality, pub acyclic, pub acyclic_group }
pub struct OntologyMetric { pub name, pub aggregate, pub over, pub by, pub description }
pub struct ClassParseError  // .reason() -> &str
pub const LIST_ITEM_TYPES: [&str; 6]
pub const CLAIM_TOKENS: [&str; 6]
pub fn parse_class(name: &str, content: &str) -> Result<OntologyClass, ClassParseError>
pub fn source_classes(classes: &[OntologyClass]) -> BTreeSet<String>
pub fn compile_class_schema(class: &OntologyClass) -> Value
pub fn is_acyclic_group(s: &str) -> bool

// yidam_core::alias — the other names a node or class declares (RFC-0076)
pub enum AliasKind { Former, Abbreviation }
pub struct Alias { pub name, pub kind, pub property }
pub enum AliasFault { NotAList, NotAnEntry, NameMissing, NameNotAString, NameEmpty, KindUnknown, UnknownKey, NotAString }
pub struct AliasVerdict { pub property, pub index, pub judgement: Result<Alias, AliasFault> }
pub fn alias_verdicts(aliases: Option<&Value>, properties: Option<&Mapping>, alias_properties: &[String]) -> Vec<AliasVerdict>
pub fn read_aliases(inst: &CorpusInstance, alias_properties: &[String]) -> Vec<Alias>

// yidam_core::prose — what a node says, given the keys its class declared
pub const ALWAYS: &str = "description"
pub fn of<'a>(inst: &'a CorpusInstance, keys: &[String], properties: &[String]) -> Vec<(String, &'a str)>
pub fn text(inst: &CorpusInstance, keys: &[String], properties: &[String]) -> String

// yidam_core::step — the step contract `yidam run` hands a step
pub const IN, OUT, STEP, INPUT_COMMIT, GRAPH, TABLES: &str
pub const NAMES: [&str; 6]
pub const COMPUTED: &str = ".yidam/computed"
pub struct StepContract { pub input_dir, pub output_dir, pub step, pub input_commit, pub graph, pub tables }
pub struct MissingName { pub name }
pub fn read_step_contract(lookup: impl Fn(&str) -> Option<String>) -> Result<StepContract, MissingName>
impl StepContract { pub fn computed_dir(&self) -> String; pub fn to_json(&self) -> Value }

// yidam_core::embed — what a node is embedded as
pub struct EmbedFields { pub prose_keys, pub prose_properties, pub retrievable_properties, pub alias_properties }
pub const PASSAGE_MAX_CHARS: usize = 1200
pub fn of<'a>(inst: &'a CorpusInstance, fields: &EmbedFields) -> Vec<(String, &'a str)>
pub fn compose_embed_text(inst: &CorpusInstance, fields: &EmbedFields) -> String
pub fn split_passages(label: &str, text: &str, max_chars: usize) -> Vec<String>

// yidam_core::uri
pub enum Kind { Node, Crate, Catalog, Skill, Decision, Issue }
pub struct Reference { pub corpus, pub kind, pub path, pub rev, pub fragment }
pub fn parse_reference(input: &str) -> Option<Reference>
pub fn render_reference(r: &Reference) -> String
pub fn reference_conforms(r: &Reference) -> bool
pub fn fragment_conforms(kind: Kind, fragment: &str) -> bool
pub fn is_slug(s: &str) -> bool
```

### Dependencies

- `serde` — derive for the model types
- `serde-saphyr` — the parser and emitter under `yidam_core::yaml`, the one module that
  names it (#991). Safe Rust, with the option set in `src/yaml/backend.rs` that read every
  tracked document of 20 repositories to the tree `serde_yaml_ng` read
- `indexmap`, `itoa`, `ryu` — what `yaml::Mapping` and `yaml::Number` are built from
- `serde_json` — the JSON forms and the compiled schema
- `toml` — parity fixture I/O

There is no git, index or markdown dependency.

---

## TypeScript SDK (`typescript/`)

**Package**: `@yidam/core`. Not published. The parity harness in this repository is the only
consumer. npm was considered and reversed. See `VERSIONING.md`, Layer 2.

The package ships TypeScript source. `package.json` maps each module to its `.ts` file under
`exports`, and `.` to `src/index.ts`, which re-exports all ten.

### API surface

```typescript
// @yidam/core/corpus
export interface CorpusInstance { class, label, description, properties, links, cites,
                                  references, refuses, not_refusals, withholds, extra }
export interface CorpusLink { target, relationship, claim_tag, source }
export interface ExternalCitation { package, node, commit, tag, span }
export interface Refusal { span, inference }
export interface NotRefusal { span }
export interface Withheld { relationship, span }
export function emptyInstance(): CorpusInstance
export function parseInstance(text: string): CorpusInstance
export function instanceToJson(i: CorpusInstance): Record<string, unknown>

// @yidam/core/git
export type CommitKind = 'Epistemic' | 'Operational'
export interface CommitEvent { hash, kind, verb, subject, context }
export const OPERATIONAL_VERBS: Set<string>
export const EPISTEMIC_VERBS: Set<string>
export function classifyCommit(hash: string, message: string): CommitEvent
export function isRecognizedVerb(verb: string): boolean

// @yidam/core/markers
export type Marker = TemplateMarker | RegenMarker
export type Fault = 'OpenArrowMissing' | 'CloseTagMissing' | 'ClosedOnAnothersTag'
export interface MalformedBlock { command, line, fault, swallowedLines, swallowedMarkers }
export interface RegenSpan { command, open, body, close, inline }
export interface Scan { markers, malformed, regen }
export function scanMarkers(text: string): Scan
export function parseMarkers(text: string): Marker[]
export function updateRegen(text: string, command: string, newContent: string): string
export function nodeRegenSpans(text: string): RegenSpan[]
export function updateNodeRegen(text: string, command: string, newContent: string): string

// @yidam/core/findings — a node's finding records, kept out of its prose
export const FINDINGS_CONTAINER = 'yidam'
export function maskFindings(text: string): string

// @yidam/core/ontology
export interface OntologyClass { name, label, description, properties, edges, metrics }
export interface OntologyProperty { name, type, description, required, unit, values, items, fields }
export interface OntologyEdge { relationship, target, direction, description, cardinality,
                                acyclic, acyclic_group }
export interface OntologyMetric { name, aggregate, over, by, description }
export const LIST_ITEM_TYPES, CLAIM_TOKENS
export class ClassParseError extends Error
export function parseClass(name: string, content: string): OntologyClass  // throws ClassParseError
export function sourceClasses(classes: OntologyClass[]): Set<string>
export function compileClassSchema(cls: OntologyClass): Record<string, unknown>
export function isAcyclicGroup(s: string): boolean

// @yidam/core/alias — the other names a node or class declares (RFC-0076)
export type AliasKind = 'former' | 'abbreviation'
export interface Alias { name, kind, property }
export function readAliases(inst: CorpusInstance, aliasProperties: string[]): Alias[]

// @yidam/core/prose — what a node says, given the keys its class declared
export const ALWAYS = 'description'
export function proseOf(inst: CorpusInstance, keys: string[], properties: string[]): [string, string][]
export function proseText(inst: CorpusInstance, keys: string[], properties: string[]): string

// @yidam/core/step — the step contract `yidam run` hands a step
export const IN, OUT, STEP, INPUT_COMMIT, GRAPH, TABLES, NAMES, COMPUTED
export interface StepContract { inputDir, outputDir, step, inputCommit, graph, tables }
export class MissingName extends Error { contractName }
export function readStepContract(lookup: (name: string) => string | undefined | null): StepContract  // throws MissingName
export function computedDir(contract: StepContract): string
export function stepContractToJson(contract: StepContract): Record<string, string | null>

// @yidam/core/embed — what a node is embedded as
export interface EmbedFields { prose_keys, prose_properties, retrievable_properties, alias_properties }
export const PASSAGE_MAX_CHARS = 1200
export function embedOf(inst: CorpusInstance, fields: EmbedFields): [string, string][]
export function composeEmbedText(inst: CorpusInstance, fields: EmbedFields): string
export function splitPassages(label: string, text: string, maxChars: number): string[]

// @yidam/core/uri
export type Kind = 'node' | 'crate' | 'catalog' | 'skill' | 'decision' | 'issue'
export interface Reference { corpus, kind, path, rev, fragment }
export function parseReference(input: string): Reference | null
export function renderReference(r: Reference): string
export function referenceConforms(r: Reference): boolean
export function fragmentConforms(kind: Kind, fragment: string): boolean
export function isSlug(s: string): boolean
export function kindFromWord(word: string): Kind | null
export function pathArity(kind: Kind): number
export function segmentsOf(r: Reference): string[]
```

### Dependencies

- `yaml` — the one runtime dependency; reads node and ontology YAML
- `vitest` — dev; the test runner
- `smol-toml` — dev; parity fixture I/O
- `@huggingface/transformers` — dev; the TypeScript runtime of the `embed_config` fixture,
  run only with `YIDAM_EMBED_PARITY=1`

---

## Python SDK (`python/`)

**Package**: `yidam-core`. Not published, for the reason given above. It needs Python 3.11 or
later.

### API surface

```python
# yidam_core.corpus
def parse_instance(text: str) -> CorpusInstance: ...
def instance_to_json(inst: CorpusInstance) -> dict: ...
# `CorpusInstance.cls`, because `class` is a Python keyword. The wire name is `class`.
# Also CorpusLink, ExternalCitation, Refusal, NotRefusal and Withheld dataclasses.

# yidam_core.git
def classify_commit(hash: str, message: str) -> CommitEvent: ...
def is_recognized_verb(verb: str) -> bool: ...
# Also CommitKind, CommitEvent, OPERATIONAL_VERBS and EPISTEMIC_VERBS.

# yidam_core.markers
def scan_markers(text: str) -> Scan: ...
def parse_markers(text: str) -> list[Marker]: ...
def update_regen(text: str, command: str, new_content: str) -> str: ...
def node_regen_spans(text: str) -> list[RegenSpan]: ...
def update_node_regen(text: str, command: str, new_content: str) -> str: ...
# Also TemplateMarker, RegenMarker, Fault, MalformedBlock, RegenSpan and Scan.

# yidam_core.ontology
def parse_class(name: str, content: str) -> OntologyClass: ...  # raises ClassParseError
def source_classes(classes: list[OntologyClass]) -> set[str]: ...
def compile_class_schema(cls: OntologyClass) -> dict: ...
def is_acyclic_group(s: str) -> bool: ...
# Also OntologyClass, OntologyProperty, OntologyEdge, OntologyMetric,
# ClassParseError (a ValueError), LIST_ITEM_TYPES and CLAIM_TOKENS.

# yidam_core.alias — the other names a node or class declares (RFC-0076)
KINDS = ("former", "abbreviation")
@dataclass
class Alias:
    name: str
    kind: str | None
    property: str | None

def read_aliases(inst, alias_properties: list[str]) -> list[Alias]: ...

# yidam_core.prose — what a node says, given the keys its class declared
ALWAYS = "description"
def of(inst, keys: list[str], properties: list[str]) -> list[tuple[str, str]]: ...
def text(inst, keys: list[str], properties: list[str]) -> str: ...

# yidam_core.step — the step contract `yidam run` hands a step
IN, OUT, STEP, INPUT_COMMIT, GRAPH, TABLES = "YIDAM_IN", ...
NAMES = (IN, OUT, STEP, INPUT_COMMIT, GRAPH, TABLES)
COMPUTED = ".yidam/computed"
class MissingName(ValueError): ...
@dataclass
class StepContract:
    input_dir: str
    output_dir: str
    step: str
    input_commit: str
    graph: str | None
    tables: str | None
    def computed_dir(self) -> str: ...

def read_step_contract(lookup: Callable[[str], str | None]) -> StepContract: ...

# yidam_core.embed — what a node is embedded as
@dataclass
class EmbedFields:
    prose_keys: list[str]
    prose_properties: list[str]
    retrievable_properties: list[str]
    alias_properties: list[str]

PASSAGE_MAX_CHARS = 1200
def of(inst, fields: EmbedFields) -> list[tuple[str, str]]: ...
def compose_embed_text(inst, fields: EmbedFields) -> str: ...
def split_passages(label: str, text: str, max_chars: int) -> list[str]: ...

# yidam_core.uri
def parse_reference(text: str) -> Reference | None: ...
def render_reference(r: Reference) -> str: ...
def reference_conforms(r: Reference) -> bool: ...
def fragment_conforms(kind: Kind, fragment: str) -> bool: ...
def is_slug(s: str) -> bool: ...
def kind_from_word(word: str) -> Kind | None: ...
# Also the Kind enum and the frozen Reference dataclass.
```

### Dependencies

- `pyyaml` — the one runtime dependency; reads node and ontology YAML
- `pytest` — the `dev` extra; the test runner
- `sentence-transformers` — the `embed` extra, used only by
  `tests/parity/test_embed_config.py`. An embedding runtime is a test subject here, not a
  capability the package offers
- `tomllib` — the standard library, since 3.11; parity fixture I/O

### Embedding and indexing

RFC-0007 retracted a Python machine-learning layer (#1031). None of it was written: no
`embed_node`, `build_index` or `query`. What the SDKs share is the text a node is embedded
as, and that is `compose_embed_text`. Building and querying an index stays in the CLI:
`yidam index build`, `yidam index verify` and `yidam retrieve`.

---

## Parity testing (`parity/`)

The harness makes divergence between the SDKs visible before it matters. When
implementations diverge, tools that depend on one SDK silently get a different answer from
tools that depend on another.

### Fixture format

Each hand-written fixture is a TOML file under `parity/fixtures/<function>/`, with the function name, a
description, an input and the expected canonical output:

```toml
# parity/fixtures/parse_markers/multiple-regen.toml
function = "parse_markers"
description = "File with two REGEN sections; both are parsed independently"

[input]
content = """
## Status

<!-- REGEN: yidam status
Fields: node count, open questions.
-->
_Run `yidam status` to populate._
<!-- /REGEN -->

## Index

<!-- REGEN: yidam corpus-index
Fields: node titles and paths.
-->
_Run `yidam corpus-index` to populate._
<!-- /REGEN -->
"""

[[expected]]
kind = "Regen"
command = "yidam status"
content = "_Run `yidam status` to populate._"

[[expected]]
kind = "Regen"
command = "yidam corpus-index"
content = "_Run `yidam corpus-index` to populate._"
```

`parity/README.md` states the contract for each function, what is out of contract, and how
to add a case.

### Running it

```
mise run parity-check
mise run parity
```

`parity-check` checks that every function in its `functions=` line has a fixture, that every
fixture directory is a function or a declared exception, and that every exception has a
section in `parity/README.md`. `yidam/cli/tests/gates/parity_implementations.rs` checks that
every SDK defines every function and loads every fixture directory, and that this page's
table matches the same list.

`parity` runs each SDK's whole test suite against the shared fixtures. The task is defined in
`mise.toml`, and so is `verify`.

---

## Design constraints

**The Rust SDK is the reference.** If a TypeScript or Python implementation diverges from a
fixture, the fix is in that SDK, not in the fixture and not in the Rust implementation,
unless the Rust implementation is demonstrably wrong. A change to the parity surface updates
all three SDKs in the same change.

**Parity fixtures are immutable once merged.** Changing a fixture's expected output is a
breaking change to the cross-SDK contract. Additions are always safe; mutations are
reviewed.

**A function lives in the SDKs and nowhere else.** The CLI calls `yidam-core` for every
parity function. A fourth copy is a fourth answer, and the gate in
`parity_implementations.rs` fails on one.

**No SDK reads git or an index.** Those are CLI concerns. A consumer that needs them calls
the `yidam` binary.
