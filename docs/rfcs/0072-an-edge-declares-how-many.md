# RFC-0072 — An edge declares how many

- **Status:** Implemented
- **Surface:** `check edge-cardinality-invalid`, `check edge-cardinality-exceeded`, `check edge-cardinality-unmet`
- **Track:** I55
- **Relates to:**
  - #1903 (an edge cannot say how many nodes it links to)
  - RFC-0049 (the warehouse contract), whose open question Q2 this answers
  - RFC-0071 (a class declares its metrics), drafted beside this one. The two share a parity
    bump and a build order (§9).
- **Versioning layers touched:**
  - **SDKs and parity.** Each SDK reads `cardinality:` on an edge and publishes it inside
    `x-yidam-edges` when it is declared (§2). The parity suite goes from 0.25.0 to 0.26.0,
    one bump shared with RFC-0071, and the SDK versions move with it as RFC-0071 states.
  - **CLI.** `lint` gains three checks, one on the class and two on its instances (§3, §4).
    `export` writes the bound into `contract.json` and the TextQL pages, and refuses a
    loosening unless `--allow-breaking` is passed (§5, §7). The editor schema in
    `yidam schema` admits the key (§2).
  - **Reports.** The graph report's edge gains `cardinality` (§5).
  - **MCP contract.** `licensed_edges` returns `cardinality` on each edge that declares one.
    That is an added output field, a minor bump from 0.42.0 to 0.43.0 (§6).
  - **The bump.** Minor for the CLI and for each SDK. No authored file has to change, because
    the key is new and optional, so the upgrade note says what the key is and that nothing is
    owed.
- **Downstream reference case:**
  - The survey in #1903, at yidam `d21ceee`, over 238 `.ont.yml` files of 19 corpora. It
    finds 843 declared edges: 717 `out`, 122 `in` and 4 with no direction. 11 descriptions
    state a cardinality in prose, all on `out` edges, in four corpora, and 32 more use
    looser wording. 57 groups declare several targets for one relationship, the largest
    eleven. 90 of the 122 `in` edges mirror an `out` edge declared on the other class. One
    corpus has a relationship with eight targets where only one entry's prose says "single".

## Summary

An edge declaration may carry `cardinality:`, one of `one`, `zero-or-one`, `one-or-more`
or `many`. It bounds how many distinct nodes each instance of the declaring class links to
by that relationship in that direction. Absent means unchecked. A class-side check holds
the declarations of one relationship to agreeing with each other, and two instance-side
checks count each instance's links against the bound. The export carries the bound into
`contract.json` and the TextQL pages, and a loosening is a breaking change.

## Problem

A warehouse consumer joining through a link table needs to know whether the join can fan
out. A class that says a case report has one region has stated a fact that the link table
cannot hold, because a link table holds any number of rows per node. Today a corpus says
it in prose, if at all: the #1903 survey finds 11 descriptions that state a cardinality, and
nothing reads them. One relationship in the survey declares eight targets and says "single"
in one entry's prose only, so a reader cannot tell whether the bound covers the whole
relationship or the one target.

RFC-0049 left this open as Q2. Its §1.1 table lists cardinality as "not declared", and its
§7 says that each of Q2 and Q3 would add an `.ont.yml` field and is its own RFC.

## Proposal

### 1. The declaration

```yaml
name: case_report
edges:
  - relationship: reported-in
    target: region
    direction: out
    cardinality: one
  - relationship: cites
    target: source
    direction: out
    cardinality: one-or-more
```

| Value | Each instance of the declaring class links to |
|---|---|
| `one` | exactly one node |
| `zero-or-one` | at most one node |
| `one-or-more` | at least one node |
| `many` | any number. Stated, and never checked. |

Absent means unchecked, which is what every edge is today. `many` is distinct from absent
only in that it states the bound was considered; no check fires on it.

**What is counted.** The bound is on the declaring class's end. For each instance of the
declaring class, the count is the number of distinct nodes at the other end. Two links to
the same node count once.

**A group is a relationship and a direction.** A class may declare one relationship
several times, once per target class. Those entries form one group, and the bound is on the
group, not on each target: a `reported-in` with targets `region` and `country` and
`cardinality: one` means one node, which is a region or a country. Every entry in a group
declares the same cardinality, or none of them declares one (§3).

**Direction.** For an `out` group, the count is the distinct nodes an instance's own links
reach by the relationship. For an `in` group, it is the distinct nodes whose links reach
the instance by the relationship. This follows the warehouse's reading of direction in
`edge_tables` in `yidam/cli/src/warehouse/contract.rs`, where an `in` declaration
on a class makes the target class the author of the link table.

A declaration with no direction is counted as `out`, as `edge_tables` reads it and as the
LSP's `declared_out` in `yidam/cli/src/cmd/lsp.rs` reads it. The tree reads a
directionless edge two ways: those two read it as `out`, while the SDK's
`source_classes` in `yidam/sdks/rust/src/ontology.rs` and the class derivations
around `pointed_classes` in `yidam/cli/src/corpus/class.rs` read it as naming both
ends. The editor schema requires `direction`. This RFC picks `out` for counting and records
`out` in the contract (§5), and leaves the general question open (Open questions, 1).

### 2. Reading it and publishing it

The SDKs read `cardinality:` on each edge entry, as written. A value that is not a string
reads as absent, and the entry is otherwise kept, as the reader already keeps an entry with
a malformed field. The SDKs do not judge the value. Whether it is one of the four is the
question §3 answers.

`x-yidam-edges` in `yidam/sdks/rust/src/ontology.rs` gains `cardinality` on an
item only when the entry declares one, so a class with no cardinality compiles to
the schema it compiles to today and no existing fixture changes. The other three keys are
written as they are now, always, with an absent direction as an empty string.

The bound is an annotation and not a JSON Schema constraint. A node's schema validates one
node's file, and an `in` bound counts links written in other nodes' files. Even an `out`
bound counts distinct resolved nodes, which a `maxItems` on `links` cannot express, since
`links` holds every relationship and two entries may reach one node.

The editor schema's edge item is closed. Its properties are `relationship`, `target`,
`direction` and `description`, with `additionalProperties: false`, so a `cardinality:` key
fails editor validation today. The item gains `cardinality` as an enum of the four values.

New parity fixtures under `compile_class_schema/` hold an edge with a bound beside an edge
without one, a value outside the four published as written, and a wrongly shaped value read
as absent.

### 3. The class-side check

**`edge-cardinality-invalid`** (Error). Reported on the class file when:

- a `cardinality:` is not one of the four values, or is not a string;
- two entries of one group (relationship and direction) declare different values;
- one entry of a group declares a value and another declares none.

A group with a disagreement is not checked on instances and is not exported with a bound,
because nothing says which value the class meant.

### 4. The instance-side checks

**`edge-cardinality-exceeded`** (Error). An instance of the declaring class reaches more
than one distinct node through a `one` or `zero-or-one` group.

**`edge-cardinality-unmet`** (Warning). An instance of the declaring class reaches no node
through a `one` or `one-or-more` group. It is a Warning because a corpus is written over
time, and a node that has not yet been linked is incomplete rather than false. An excess is
an Error because a link that should not be there is a statement the corpus is making now.

**Which links are counted.** Only links between instances, as
`instance_links` in `yidam/cli/src/corpus/edges.rs` yields them: a link to the
class file or into the catalog is a citation, not a relationship, and a link that resolves
to nothing is `dangling-edge`'s finding. Of those, only links whose other end is an
instance of one of the group's target classes are counted. A link to an instance of another
class is already `edge-target-class` or `unlicensed-edge`'s finding, and counting it here
would report one mistake twice. An entry with no `target:` licenses any class, so a group
holding one counts links to every instance. A self-link counts, as one node.

The licensing checks ignore direction: a relationship declared on a class licenses that
class's instances to write it, whichever direction the declaration says. The count cannot
ignore it, because the two directions count different links. A corpus whose `in`
declarations are written to license links that its own instances author will see
`edge-cardinality-unmet` on an `in` group it meant as `out`.

### 5. What is exported

**`contract.json`.** Each class table gains `cardinality`, a list with one item per group
the class declares with a valid bound:

```json
"cardinality": [
  {
    "relationship": "reported-in",
    "direction": "out",
    "targets": ["country", "region"],
    "cardinality": "one"
  }
]
```

The list is on the class table, not on the link table, because a group does not map to one
link table. An `in` group on a class with targets T1 and T2 is written into two link tables,
one authored by each target class, and its bound counts the rows of both together. `direction`
is `out` or `in`, with a directionless group recorded as `out` (§1). The field is read with
`serde(default)`, so the format version stays 1, as RFC-0071 §5 states for `metrics`.

**TextQL.** The `## Links` section of a class page, written by
`class_page` in `yidam/cli/src/warehouse/textql.rs`, lists one row per link table
the class appears in, not one per declaration. It gains a column for the bound. A row
shows this class's own declared bound for the group that the row's relationship and
direction belong to. When an `in` group spans several link tables, each of its rows shows
the bound, and a note under the table says that those rows count together. A row that
exists because another class declared the edge shows no bound.

**The graph report.** Each declared edge in `classes[].edges` gains `cardinality` when
declared, as written, and is omitted when not. The report schema gains the field. No golden
reaches it: the report fixture declares no bound, and declaring one would move every golden
graded against it. A suite test, `graph_declarations.rs`, reaches it instead.

**Not exported.** No BigQuery constraint is written: a link table has no column that a
`UNIQUE` or `NOT NULL` could hold to a bound across two tables, and BigQuery does not
enforce either. No column replaces a `one` link table (§8).

### 6. The MCP contract and the editor

`licensed_edges` returns, per declared edge, its relationship, target, direction and
description. Each edge gains `cardinality` when it declares one. The tool's output schema
admits the field, and the contract takes a minor bump from 0.42.0 to 0.43.0, recorded in each
place that holds the version and in the `CONTRACT_SHA` ledger. Only the Rust CLI serves the
tool.

The LSP reports the three checks as diagnostics, as it reports every lint check. Link
completion is unchanged: its detail is held by the `link_completion` parity fixture, shared
with the extension, and a bound is not needed to choose a relationship.

### 7. Evolution

The export compares the bound of each group with the last contract it wrote.

| From | To | Kind |
|---|---|---|
| `one` | anything else, or removed | Breaking |
| `zero-or-one` | `one-or-more` or `many`, or removed | Breaking |
| `one-or-more` | `zero-or-one` or `many`, or removed | Breaking |
| `many` | removed | Not compared |
| absent | anything | Not compared: a first declaration |
| any | a tighter value (`zero-or-one` or `one-or-more` to `one`; `many` to any) | Not compared |

A loosening is breaking because a consumer that joined without guarding against a fan-out
was promised it could, and a consumer that used an inner join was promised a floor.
`one-or-more` to `zero-or-one` adds a ceiling but drops the floor, so it is a loosening.
Removing `many` loosens nothing.

A breaking change is refused, and with `--allow-breaking` it is recorded with a reason and
no statement, as RFC-0071 §7 states for a metric, because there is no DDL to alter.

### 8. Not in v1

- **An inverse end.** A bound on how many nodes link to an instance, declared on the class
  that does not declare the edge, is not expressible except by declaring the `in` mirror.
  90 of 122 surveyed `in` edges already mirror an `out`, so the mirror is the usual form.
- **A column in place of a link table** for a `one` group. The contract keeps one link table
  per relationship.
- **OWL cardinality restrictions** in any export.

### 9. Build order

Shared with RFC-0071.

1. Both RFCs.
2. The SDKs, with one parity bump to 0.26.0 for both.
3. In the CLI: the class declaration, `edge-cardinality-invalid`, the editor schema and the
   upgrade note. RFC-0071's `migrate` guards land here too. This RFC adds no `migrate`
   guard.
4. `edge-cardinality-exceeded` and `edge-cardinality-unmet`.
5. The graph report, the MCP contract and the LSP diagnostics.
6. The exports.
7. Both RFCs move to `Implemented`.

## What this does not touch

- **The instance files.** Nothing is written into them; a bound is read from the class.
- **`edge_policy:`** and the licensing checks. A bound counts what is licensed and changes
  nothing about what is.
- **`outgoing: optional`.** It exempts a class from `orphan-out` and from nothing else.

## Migration & compatibility

The key is new and optional, so every corpus reads as it did, except in the editor, where
an edge carrying a key named `cardinality` fails validation today and passes after. The
first export after the upgrade reads every declared bound as a first declaration, which is
not compared.

## Alternatives considered

- **A bound per target, not per group.** Rejected: "one region or country" is the common
  case among the 57 multi-target groups, and a per-target `one` would allow one of each.
- **`min:` and `max:` integers.** More general, and nothing in the survey states a bound
  other than zero, one or unbounded. Four words are easier to read and to compare.
- **An Error for an unmet bound.** Rejected: a corpus is written over time, and every new
  node would fail the gate until its links were written.
- **Publishing the bound as JSON Schema.** Not possible for an `in` group, and not exact for
  an `out` one (§2).

## Open questions

1. **How a directionless edge should read in general.** Counting needs one answer, and this
   RFC takes `out`, as the warehouse and the LSP do. The class derivations read it as both
   ends. Written: `out` for counting and in the contract; the wider question is left to its
   own issue.
2. **How `outgoing: optional` interacts with `one` or `one-or-more`.** A class may say its
   instances need not link out and also declare a floor on one relationship. Written:
   nothing; the floor applies, and `outgoing: optional` still only exempts `orphan-out`.
   Whether the two should be reported as contradicting is unresolved.
3. **Whether a group may declare its bound once.** A relationship with eight targets then
   repeats one word eight times. Written: every entry repeats it, and a group that mixes
   declared and undeclared entries is `edge-cardinality-invalid`. The surveyed relationship
   where one entry of eight says "single" is the ambiguity the key exists to remove.
4. **Whether completion should show the bound.** Written: no, because the
   `link_completion` fixture holds the completion detail across the CLI and the extension,
   and widening it is a parity change of its own.
