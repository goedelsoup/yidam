# RFC-0071 — A class declares its metrics

- **Status:** Implemented
- **Surface:** `check metric-declaration-invalid`, `check metric-sums-a-ratio`
- **Track:** I54
- **Relates to:**
  - #1902 (a class cannot say which of its number properties may be summed)
  - RFC-0049 (the warehouse contract), whose open question Q3 this answers
  - RFC-0072 (an edge declares how many), drafted beside this one. The two share a parity
    bump and a build order (§9).
  - RFC-0040 (the `number` property type) and RFC-0044 (a declared value set), whose
    lenient reading a metric entry follows
- **Versioning layers touched:**
  - **SDKs and parity.** Each SDK reads a class's `metrics:` list and publishes it in the
    compiled schema as `x-yidam-metrics` (§2, §4). The parity suite goes from 0.25.0 to
    0.26.0, one bump shared with RFC-0072. yidam-core goes from 0.15.0 to 0.16.0, and the
    TypeScript and Python SDKs go from 0.12.0 to 0.13.0.
  - **CLI.** `lint` gains two checks (§3). `migrate` keeps a metric pointing at a property
    that is renamed or retyped (§6). `export` writes the metrics into `contract.json` and the
    TextQL pages, and refuses a metric that is removed or redefined unless `--allow-breaking`
    is passed (§5, §7). The editor schema in `yidam schema` admits the key (§2).
  - **Reports.** The graph report gains `classes[].metrics` (§5).
  - **MCP contract.** None. No tool reads or returns a metric.
  - **The bump.** Minor for the CLI and for each SDK. No authored file has to change, because
    the key is new and optional, so the upgrade note says what the key is and that nothing is
    owed.
- **Downstream reference case:**
  - The survey in #1902, at yidam `d21ceee`, over 238 `.ont.yml` files of 19 corpora. It
    finds 77 `number` properties on 41 classes in 11 corpora. 17 of them declare a `unit:`,
    in five corpora, and 37 sit beside a sibling property that holds a unit. By reading,
    about 11 are summable quantities, 28 are bounds, 33 are point values and 5 are ids. One
    property holds a metric's result as a stored value. Ten classes in nine corpora model a
    measure as a node, and `measure` is a class name in two corpora.

## Summary

A class may declare a `metrics:` list. Each entry names one aggregate over the class's
instances: a `count` of them, or the `sum`, `avg`, `min` or `max` of one `number` property,
optionally split by one `string` property. The declaration is what a warehouse consumer
needs and cannot work out: which numbers may be added, and which only compared. The unit
is not restated, because the property already carries it. Two lint checks hold the
declaration to the class, and the export carries the valid ones into `contract.json` and
the TextQL pages. The graph report shows them as read. Removing or redefining a metric is a
breaking change.

## Problem

A `number` property says what one instance holds. It does not say what the column means
when the rows are put together. A sum of a count of cases is meaningful. A sum of a
temperature, a percentage or an upper bound is a number with no meaning, and the contract
gives an analyst no way to tell the two apart. The #1902 survey reads about 11 of 77
number properties as summable. The rest are bounds, point values and ids, and nothing in
the class file says which is which.

RFC-0049 left this open as Q3. It states the gap in its §1.1 table and in §5.3, and its
§7 says that each of Q2 and Q3 would add an `.ont.yml` field and is its own RFC.

The tree today differs in three places from what #1902 assumes. Each is a correction to the
issue's premises, and the design is written against the tree.

- **No `.tql` file and no count metric exist.** RFC-0049 §5.3 says that v1 emits `count`
  per class, but that is prose in the RFC, not code. The TextQL export in
  `class_page` in `yidam/cli/src/warehouse/textql.rs` writes Markdown pages and
  CSV, and no source file under `yidam/cli/src` names a `.tql` file. #1399, which asks for
  `schema.tql`, is open. This RFC does not add a `.tql` file and does not invent a count
  metric.
- **A unit does not reach `contract.json`.** The SDK's property carries `unit` and the
  compiled schema publishes it as `x-yidam-unit`. But the CLI's
  `ClassProperty` in `yidam/cli/src/corpus/class.rs` has no `unit` field, and the
  contract's `Column` in `yidam/cli/src/warehouse/contract.rs` has none either. The
  graph report's property has no unit. A metric that inherits its unit therefore has to
  read it in the CLI first (§5).
- **Across the SDKs, the parity fixtures grade only the compiled schema of a class.** The
  fixtures under `yidam/sdks/parity/fixtures/compile_class_schema/` hold a class file and
  the schema each SDK compiles from it. `link_completion/` reads a class's edges for
  completion, and `reports/` is graded against the CLI alone; the parity README says no SDK
  implements it. No parity fixture grades a lint finding or an export. The parity cases
  this RFC adds are compiled-schema cases (§4), and the checks are graded by the CLI's own
  tests, the report goldens and the conformance cases.

The word "metric" is already taken in two places, and the docs have to keep them apart.
Ten surveyed classes model a measure as a node, a class named `metric` or `measure` whose
instances are themselves measurements. That is a modelling choice inside a corpus, and
this RFC does not touch it. The CLI also uses "metric" in `yidam/cli/src/kuten.rs` and in
`yidam/cli/src/cmd/practice.rs`, for figures about the practice, not about a corpus. The
key is `metrics:`, not `measures:`, so it does not read as a declaration of the node class.

## Proposal

### 1. The declaration

```yaml
name: case_report
properties:
  - name: cases
    type: number
    unit: cases
  - name: positivity
    type: number
    unit: percent
  - name: region
    type: string
metrics:
  - name: total_cases
    aggregate: sum
    over: cases
    by: region
    description: Reported cases, summed per region.
  - name: reports
    aggregate: count
  - name: peak_positivity
    aggregate: max
    over: positivity
```

An entry has five keys.

| Key | Required | Meaning |
|---|---|---|
| `name` | yes | The metric's name. Unique within the class, and not equal to any property's name. |
| `aggregate` | yes | One of `count`, `sum`, `avg`, `min`, `max`. |
| `over` | on all but `count` | A property of the class whose type is `number`. On `count` it is forbidden, because a count counts instances, not values. |
| `by` | no | One property of the class whose type is `string`, not equal to `over`. |
| `description` | no | Prose, as on a property. |

**`by` gives one figure per group and no total.** A metric with `by: region` has one value
for each region, and no value across regions. An instance whose `by` property has no value
goes into one group with no name. A total across groups is not part of v1 (§8).

**The unit is inherited.** A metric has no `unit:` key. A `sum`, `avg`, `min` or `max` is
in the unit of its `over` property, and a `count` is a count of instances. Restating the
unit on the metric would give two places to keep in step and no rule for when they differ.

**There is no `additive:` key.** Whether a metric's values may be combined again follows
from its aggregate, so the RFC states the rule once for each, and the docs carry it:

| Aggregate | Combining the figures of two disjoint sets of instances |
|---|---|
| `count` | Add them. |
| `sum` | Add them. |
| `min` | Take the smaller. |
| `max` | Take the larger. |
| `avg` | Not from the two averages alone. It needs each set's count, so an `avg` is re-derived from a `sum` and a `count` over the same rows. |

### 2. Reading it

The SDKs read `metrics:` the way they read `properties:`. The reading is lenient and goes
entry by entry: an entry that is not a mapping, or that has no usable `name`, is skipped,
and the others are kept. A kept entry's other keys are read as written, and a key of the
wrong shape reads as absent. A top-level `metrics:` that is not a list reads as absent. The
SDKs do not judge an entry. Whether its `aggregate` is one of the five, and whether its
`over` names a number, is the question §3 answers. This matches the class reader's handling of a malformed field, which the
fixture `a-malformed-field-is-read-alone.toml` holds, and of a wrongly shaped key, which
`a-wrongly-shaped-top-level-key-reads-as-absent.toml` holds.

The CLI's class reader deserializes
`ClassFields` in `yidam/cli/src/corpus/class.rs` with plain serde. It ignores an
unknown key, so a class that declares `metrics:` today reads as if it had not. A strictly
typed field would turn one malformed entry into a malformed class, so the field is read as
a list of loose values and each entry is checked on its own, which is what §3's
`metric-declaration-invalid` reports.

`yidam schema` writes the editor schema (the committed copy is
`yidam/sdks/conformance/schemas/corpus-ontology.json`). Its top level admits any key, so
`metrics:` passes validation today with no completion and no check. The schema gains a
`metrics` array whose items name the five keys, with `aggregate` as an enum.

### 3. Two checks

**`metric-declaration-invalid`** (Error). An entry is reported, with what is wrong, when:

- it is not a mapping, or its `name` or `aggregate` is missing or not a string. A `name`
  that is empty after trimming is missing;
- its `aggregate` is not one of the five;
- its `name` repeats another metric's name, or equals a property's name;
- its `over` is missing on a `sum`, `avg`, `min` or `max`, or present on a `count`;
- its `over` names no property of the class, or a property whose type is not `number`;
- its `by` names no property of the class, or a property whose type is not `string`;
- its `by` equals its `over`.

A reported entry is not exported (§5). The rest of the class is unaffected.

**`metric-sums-a-ratio`** (Warning). A `sum` whose `over` property declares a unit of
`percent`, `%` or `ratio` is reported. The unit is trimmed and compared with ASCII case
folded. The list is closed and short on purpose: these are the units that the #1902 survey
finds on a number that cannot be added. A sum of percentages is almost always a mistake,
and an `avg` or a `max` of one is not.

The check is a Warning, not an Error, because a closed list of units can be wrong in both
directions. It cannot see a ratio declared with no unit, or with a unit spelled another
way. It is a prompt to look, and a metric it reports is still valid and still exported.

### 4. The compiled schema

`compile_class_schema` in `yidam/sdks/rust/src/ontology.rs` gains one annotation,
beside `x-yidam-edges`:

```json
"x-yidam-metrics": [
  { "name": "total_cases", "aggregate": "sum", "over": "cases", "by": "region" },
  { "name": "reports", "aggregate": "count" }
]
```

Each item carries `name`, and carries `aggregate`, `over` and `by` only when the entry
declares them. The description is left out, as it is from `x-yidam-edges`. The annotation
is absent when the reader keeps no metric, so a class without one compiles to the schema
it compiles to today, and no existing fixture changes.

This differs from `x-yidam-edges`, which writes `relationship`, `target` and `direction` on
every item and writes an absent direction as an empty string. A metric's `over` and `by`
are omitted when absent instead, because an empty string would read as a property named
nothing.

The annotation publishes what the reader kept, as written, and not only what §3 accepts.
`x-yidam-edges` does the same: it publishes an edge whose target no class declares. The
rules of §3 then live in one place, the lint check, and three readers do not each restate
them. A class that passes lint publishes only valid metrics.

New parity fixtures under `compile_class_schema/` hold: a `sum` with its `over`; a `count`;
a `by`; an aggregate outside the five, published as written; an entry that is not a mapping
and an entry with no name, each skipped alone; a `metrics:` that is not a list; and a bad
metric beside `properties:` and `edges:` that read as they did.

### 5. What is exported

Only valid metrics are exported. An invalid one is named in the export's output as skipped.

**`contract.json`.** Each class table gains `metrics`, a list in declaration order:

```json
"metrics": [
  {
    "name": "total_cases",
    "aggregate": "sum",
    "over": "cases",
    "by": "region",
    "unit": "cases",
    "description": "Reported cases, summed per region."
  }
]
```

`over` and `by` name columns of the same table. `unit` is the `over` property's declared
unit, and is absent when it has none and on a `count`. The field is read with
`serde(default)`, so a `contract.json` written before this change reads as having no
metrics, and `CONTRACT_FORMAT_VERSION` in `yidam/cli/src/warehouse/mod.rs` stays 1.
To fill `unit`, the CLI's class reader learns to read a property's `unit:`, which it ignores
today.

**TextQL.** Each class page gains a `## Metrics` section after `## Columns`: one row per
metric, with its name, aggregate, column, grouping column, unit and description, and the
re-aggregation rule for its aggregate from §1. A class with no metric has no section.

**The graph report.** Each entry of `classes[]` gains `metrics`: the entries the reader
kept, as written, each with the inherited `unit` (Open questions, 4). The report's property carries no unit today, so the metric is
where a reader of the report first sees one. A class that keeps no entry has no `metrics`
key. The report schema gains the field. No golden reaches it: the report fixture declares no
metric. A suite test, `graph_declarations.rs`, reaches it instead.

**Not exported.** No BigQuery DDL is written for a metric. A metric is a query over a table,
not a column of it, and BigQuery has no declaration for one that is not a view (§8). No
`.tql` file is written, since none exists (Problem).

### 6. `migrate`

`plan_property_rename` in `yidam/cli/src/cmd/migrate.rs` rewrites the class file's
declaration of the renamed property. Today it rewrites every `name:` scalar in the file that
equals the old name. A metric whose `name:` happened to equal it would be renamed too, and
its `over:` and `by:` would not be. With this RFC the rename:

- rewrites each metric's `over:` and `by:` that names the old property;
- does not rewrite a metric's `name:`, because a metric's name is not a property's name;
- refuses a new name that equals a metric's name, as it refuses one that equals a
  property's, since §3 forbids the two to be equal.

`plan_property_retype` in `yidam/cli/src/cmd/migrate.rs` checks that each
instance's value can be converted. With this RFC it also refuses to move a property off
`number` while a metric names it in `over`, and off `string` while a metric names it in
`by`. The refusal names the metric, so the author removes or redefines it first.

The upgrade note in `.changes/upgrading/` says that `metrics:` exists and that nothing is
owed by an existing corpus.

### 7. Evolution

The export compares the contract it is about to write with the one it wrote last
(RFC-0049 §6; `diff` in `yidam/cli/src/warehouse/evolution.rs`). Metrics join
that comparison.

| Change | Kind |
|---|---|
| A metric is added | Not a schema change. Nothing is altered and nothing is reported. |
| A metric is removed | Breaking |
| A metric's `aggregate`, `over` or `by` changes | Breaking |
| A metric's `description` changes | Not compared, as a column's description is not |
| The inherited unit changes | Not compared (Open questions, 6) |

A breaking metric change is refused, as a dropped column is. With `--allow-breaking` it is
recorded with a reason and no statement, because a metric has no DDL to alter. The
BigQuery writer already records a tightening this way: it writes comments and no
statement, and its test
`each_breaking_change_has_its_statement_or_its_reason_for_none` holds that each change
has one or the other.

A metric on a table that is dropped is reported with the table's drop and not again on its
own. A metric that becomes invalid is skipped by the export (§5), so the comparison reads
it as removed and refuses it. The export's output names it as skipped in the same run, so
the author can see that the removal is a fault in the declaration.

### 8. Not in v1

- **Ratio metrics**, one metric divided by another. The sum-and-count rule for `avg` is the
  one case v1 states.
- **Filters**, a metric over the instances that meet a condition.
- **`count_distinct` and percentiles.** Neither can be combined again from its parts, and
  each needs its own rule.
- **Metrics over edges**, such as a count of links. A metric is over a class's own rows.
- **More than one `by`.**
- **A total across groups.**
- **A warehouse view** that computes a metric. The contract declares; it does not compute.

### 9. Build order

Shared with RFC-0072.

1. Both RFCs.
2. The SDKs, with one parity bump to 0.26.0 for both.
3. In the CLI: the class declaration, the class-side lint, the `migrate` guards and the
   upgrade note.
4. The instance-side lint (RFC-0072 §4). This RFC has none.
5. The graph report, the MCP contract (RFC-0072 only) and the LSP diagnostics.
6. The exports.
7. Both RFCs move to `Implemented`.

## What this does not touch

- **A class that models a measure as a node.** Its instances stay instances, and nothing
  reads them as declarations.
- **The MCP contract.** No tool reads or returns a metric.
- **The instance files.** No check reads an instance to evaluate a metric. A metric is a
  declaration about the rows, and nothing computes it.
- **`unit:` on a property.** It is read in one more place (§5), and its meaning is unchanged.

## Migration & compatibility

The key is new and optional, so every corpus reads as it did. A corpus that already has a
`metrics:` key, holding something else, now gets `metric-declaration-invalid` findings for
each entry that does not fit. No class file in this repository declares one, and the #1902
survey does not report one. A `contract.json` written before the change reads as having
no metrics, so the first export after the upgrade reads every metric as added, which is not
a schema change.

## Alternatives considered

- **`unit:` on the metric.** Rejected: two places to state one unit, and no rule for when
  they differ. A metric whose result is in a different unit from its column is a ratio or
  a conversion, and neither is in v1.
- **`additive: true | false` on a property, in place of metrics.** It is one flag where the
  question has more than two answers: a bound may be taken as a `max` but not summed, and an
  `avg` combines only with a count. The aggregate already carries the rule.
- **The key `measures:`.** Rejected because it reads as a declaration of the measure node
  class that ten surveyed classes already model.
- **Strict reading, where one bad entry fails the class.** Rejected: it would turn a typo in
  a metric into a `malformed` class and lose every check on its instances.
- **An Error for summing a ratio.** Rejected because the unit list is closed and cannot see
  a ratio with no unit, so an Error would be both too strict and not strict enough.

## Open questions

1. **What a metric's `name` may hold.** No rule constrains a property's name beyond being a
   non-empty string, and the export writes a metric's name as a value, not an identifier.
   Written: the same rule as a property, so any non-empty string.
2. **Whether `by: x` with `over: x` can be seen alone.** `over` must be a `number` and `by`
   a `string`, so a `by` equal to `over` always also fails one of the type rules. Written:
   the rule is stated anyway and reported as its own reason, so the finding says what the
   author did rather than only which type is wrong.
3. **Whether an invalid metric should be refused by the export, not skipped.** Skipping it
   reads as a removal, and the removal is refused as breaking, so a previously valid metric
   that becomes invalid already stops the export. Written: skip and name it, and let the
   evolution rule refuse.
4. **Whether the graph report should carry invalid metrics.** Written: the report carries
   the metrics that the reader kept, which are the mappings with a usable `name`, whether
   or not §3 reports them, so a consumer of the report sees what the lint sees.
5. **Whether `metric-sums-a-ratio` should read a sibling unit property.** 37 surveyed
   numbers carry their unit in a sibling property, and the check cannot see those. Written:
   it reads only `unit:`.
6. **Whether a changed unit redefines a metric.** A sum of cases that becomes a sum of
   thousands of cases is a different number under the same name. But the contract carries
   no unit on a column today, so the same change to the column itself passes unreported.
   Written: not compared, so a metric is held to what its column is held to. A unit on the
   column, compared for both, is the fuller answer and belongs to RFC-0049.
