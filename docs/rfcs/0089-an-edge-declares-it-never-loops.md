# RFC-0089 — An edge declares it never loops

- **Status:** Implemented
- **Surface:** `check edge-cycle`
- **Track:** I72
- **Relates to:**
  - #2302, which this answers.
  - #2313 (parent epic, uses outside research).
  - RFC-0072 (an edge declares how many). This is the second structural bound an edge may
    carry. It is read beside `cardinality:`, published where that is published, and counted
    over the same links.
- **Versioning layers touched:**
  - **SDKs and parity.** Each SDK reads `acyclic:` on an edge and publishes `acyclic: true`
    inside `x-yidam-edges` when it is declared (§2). The parity suite goes from 0.29.0 to
    0.30.0. `yidam-core` gains a public field, so its minor version moves, and the other two
    SDKs move with it.
  - **CLI.** `lint` gains one check, `edge-cycle`, at Error (§3). The editor schema in
    `yidam schema` admits the key (§2).
  - **Reports.** The graph report's edge gains `acyclic` (§4).
  - **MCP contract.** `licensed_edges` returns `acyclic` on each edge that declares it. That
    is an added output field, a minor bump from 0.50.0 to 0.51.0 (§4).
  - **The bump.** Minor for the CLI and for each SDK. No authored file has to change, because
    the key is new and optional.
  - **Amended by #2382.** `acyclic:` may name a group. Parity 0.31.0 to 0.32.0, `yidam-core`
    0.22.0 to 0.23.0, the other two SDKs 0.18.0 to 0.19.0, and the MCP contract 0.51.0 to
    0.52.0. See the amendment at the end.
- **Downstream reference case:**
  - A curriculum whose units declare `requires` between one another, a rulebook whose
    sections declare `amends`, and a parts list whose parts declare `part-of`. Each is one
    of the uses #2313 collects, and in each a loop is a data-entry slip two files apart.

## Summary

An edge declaration may carry `acyclic: true`. It says that following the relationship from
any node never comes back to that node. A lint check, `edge-cycle`, reports every set of
nodes that reach one another through such a relationship, once per set, and names every node
in it. An edge that does not declare the key is not checked.

## Problem

An edge declares its relationship, its target, its direction and, since RFC-0072, how many
nodes it links to. Nothing declares that following it never comes back. A loop over
`requires`, `part-of`, `amends` or `depends-on` passes `lint` and `graph-check`.

- **A curriculum.** A prerequisite loop is a unit nobody can start.
- **A rulebook.** An amendment chain that loops has no current wording.
- **A parts list or a service map.** A part that contains itself, or a dependency that waits
  on itself.

In each, the loop is two files that each look right alone. `query --paths A B` finds the
typed paths between two nodes the caller names, so it finds a loop only for a reader who
already suspects the pair. Three doc comments in the CLI reason about an "acyclic
self-relation", and no key or check states one.

## Proposal

### 1. The declaration

```yaml
name: unit
edges:
  - relationship: requires
    target: unit
    direction: out
    acyclic: true
```

`acyclic: true` declares the relationship loop-free. `acyclic: false` and an absent key are
the same: unchecked, which is what every edge is today. A value that is not a boolean reads as
absent, as the SDKs read every malformed field. The editor schema types the key as a boolean,
so the editor reports such a value where it is written.

**The bound is on the relationship, not the target.** A loop is a path, and a path may cross
the targets of one group. So the key is read per group, a relationship and a direction as
RFC-0072 §1 forms it, and a group is acyclic when any of its entries says so. An entry that
declares it alone constrains the relationship. Open questions, 1 says why entries are not
held to agree.

**Not every self-relation is loop-free.** A symmetric relationship is written at both ends,
as `same-kana-as` is in `examples/language-documentation`, and every pair of it is a loop of
two. Such an edge does not declare the key.

### 2. Reading it and publishing it

The SDKs read `acyclic:` on each edge entry. `true` is declared. Anything else, `false`
included, is not. `x-yidam-edges` gains `acyclic: true` on an item only when its entry
declares it, so a class that declares nothing compiles to the schema it compiles to today and
no existing fixture changes.

The bound is an annotation and not a JSON Schema constraint. A node's schema validates one
node's file, and a loop is made of links written in several files.

The editor schema's edge item is closed (`additionalProperties: false`), so an `acyclic:` key
fails editor validation today. The item gains `acyclic` as a boolean.

A new parity fixture under `compile_class_schema/` holds an edge declared acyclic beside one
declared `false` and one with a value that is not a boolean, which are both published without
the key.

### 3. The check

**`edge-cycle`** (Error).

**Which links are walked.** For each relationship R, the links walked are the links between
instances that `instance_links` in `yidam/cli/src/corpus/edges.rs` yields, written with R, and
covered by a declaration. A link is covered when one of these holds:

- the class of the node that writes it declares R `out`, or with no direction, acyclic;
- the class of the node it reaches declares R `in` acyclic.

Reversing every link of a loop leaves a loop, so direction decides only which declaration
covers a link, as RFC-0072 §1 reads it. A link to a class file or into the catalog is a
citation, and a link that resolves to nothing is `dangling-edge`'s finding; neither is walked.

The other end's class is not filtered, unlike RFC-0072 §4's count. A count that included a
link to the wrong class would report one mistake twice. A loop through that link is a second
mistake, and removing either link does not fix the other.

**What one finding is.** The nodes that reach one another through R form one strongly
connected component. Every component of two or more nodes is one finding, and so is a single
node that links to itself. A component may hold many loops: two loops through one node are one
tangle, and a reader untangles it once. So the count of findings is the count of tangles, never
the count of loops, which can grow exponentially in the nodes.

**Where it is reported.** On the node of the component whose repository path sorts first. The
anchor stays the same however the corpus is read or ordered. The message names R, the number
of nodes and every node, in path order, and one shortest loop through the anchor:

```text
`requires` is declared acyclic, and 3 nodes reach one another by it: `a`, `b`, `c`. One loop: `a` → `b` → `c` → `a`
```

The loop is walked in the direction the links are written, so every node of a component
writes one of its links, the anchor included. The finding spans the anchor's `links:` block.

**Why Error.** No corpus declares the key yet, so nothing that exists today is put in debt.
A loop over a relationship declared loop-free is a statement the corpus is making now, as an
excess over a `one` bound is in RFC-0072 §4.

`graph-check` is unchanged.

### 4. What is published

**The graph report.** Each declared edge in `classes[].edges` gains `acyclic: true` when
declared, and the key is omitted otherwise. The report schema gains the field. No golden reaches it,
for RFC-0072 §5's reason, so `graph_declarations.rs` does.

**The MCP contract.** `licensed_edges` gains `acyclic: true` on each edge that declares it,
and omits the key otherwise. The tool's output schema admits the field. The contract takes a
minor bump, 0.50.0 to 0.51.0.

The LSP reports `edge-cycle` as a diagnostic, as it reports every lint check.

### 5. Not in v1

- **The warehouse export.** Left out here, and carried since #2381. See the amendment at the
  end.
- **A loop across relationships, unless they are grouped.** A loop that goes out by `requires`
  and back by `part-of` is reported only when both name one acyclic group. Each `true` still
  bounds its own relationship. The amendment below records how #2382 settled it.
- **A topological order.** Nothing lists the order a loop-free relationship implies. A
  curriculum's reading order is not a check, and no query lists it either. #2384 asked whether
  one should, and it was declined. A query does give the two ends of the order, and the graph
  report holds the links to sort the rest. The last amendment below says how, and why.

## What this does not touch

- **The instance files.** Nothing is written into them.
- **`cardinality:`** and its three checks. The two keys are read side by side and judged
  apart.
- **`edge_policy:`** and the licensing checks. A loop is walked over links whatever their
  licence.

## Migration & compatibility

The key is new and optional, so every corpus reads as it did, except in the editor, where an
edge carrying a key named `acyclic` fails validation today and passes after.

## Alternatives considered

- **One finding per loop.** It says "each loop once" literally, but the number of simple
  loops in one tangle grows exponentially, and every one of them is fixed by the same edit.
- **A class-side check that every entry of a group agrees**, as `edge-cardinality-invalid`
  holds `cardinality:`. Rejected for v1: a count differs per target, and a path does not, so
  one entry is enough to state it.
- **Declaring it on the relationship once, outside any class.** No such declaration exists. A
  relationship is named only on the edges of classes, and this keeps the key there.
- **A Warning.** Rejected: unlike a bound nobody has met yet, a loop is never an incomplete
  corpus. It is a false one.

## Open questions

1. **Whether the entries of a group should be held to agree.** Written: no, and one `true`
   makes the group acyclic. If a corpus is found that declares the key on some targets and
   means it only for those, this is the place to narrow it.
2. **Whether `graph-check` should refuse a loop.** Written: no. `graph-check` holds the
   structure every corpus shares, and this is a bound a class opts into.

## Amendment — relationships that name one group are one order (2026-12-12)

§5 left a loop across relationships unreported, and #2382 asked how to report it. Three
options were offered: a group named on each edge, a corpus-level list, or declining. The
first was chosen. This records it.

**1. The declaration.** `acyclic:` accepts `true` or a group name.

```yaml
name: unit
edges:
  - relationship: requires
    target: unit
    direction: out
    acyclic: prerequisite
  - relationship: builds-on
    target: unit
    direction: out
    acyclic: prerequisite
```

`false` and an absent key are unchanged. `true` behaves as a group of one, exactly as before.

**2. What a group name is.** A group name is a kebab-case slug, as `is_slug` in each SDK reads
one: lowercase letters and digits joined by single hyphens. `true` and `false` written as
strings are not group names. They read as absent, as a quoted `"true"` always has. Nor are `y`,
`n`, `yes`, `no`, `on` and `off`, which YAML 1.1 reads as booleans, so `acyclic: no` declares
nothing in every SDK. An empty string is not a slug, so it reads as absent too. So does a phrase with a space or a capital.
The editor schema states the same rule, so it underlines such a value where it is written.

**3. What is walked together.** Every relationship that names one group is walked as one
graph. A relationship named in two groups joins them, so groups that share a relationship are
one order. A relationship declared only `true` is walked alone. So two relationships each
declared `true` are still walked apart, and every finding from before this amendment stands.

Which links are walked is unchanged from §3. A link is covered by a declaration of its own
relationship. The group decides only which graph a covered link is walked in.

**4. A group name is not a relationship name.** The two are kept apart. A relationship that
names a group `requires` joins nothing to the relationship `requires`. That relationship joins
only by naming the group too. So `requires` declaring `acyclic: requires` is a group of one,
and reads as `true`. Joining is declared at every member and never inferred.

**5. Why it is declared and not inferred.** The union of every acyclic relationship is wrong.
A relationship and its inverse, `contains` and `part-of` written from both ends, form a loop
of two in the union by construction. Each is loop-free alone. So relationships are walked
together only when each one says so.

**6. What one finding is.** A tangle in a group's graph is one finding, as §3 says of one
relationship. When its links use one relationship, the message is the one §3 shows. When they
use two or more, the message names every one of them and the group:

```text
`builds-on` and `requires` are declared one acyclic group, `prerequisite`, and 2 nodes reach one another by them: `a`, `b`. One loop: `a` → `b` → `a`
```

**7. What is published.** Each SDK's `OntologyEdge` keeps `acyclic` as a boolean, now true for a
group as well. It gains `acyclic_group`, the name, empty for `true` and for nothing. Each SDK
gains `is_acyclic_group`. `x-yidam-edges`, the graph report and `licensed_edges` carry the
name as the value of `acyclic`, and `true` where the edge says `true`. Each omits the key
otherwise. A new parity fixture, `an-edge-names-an-acyclic-group.toml`, holds the read. A new
MCP case, `an-acyclic-group-is-named.json`, holds the field.

**8. Versioning layers touched.**

- **SDKs and parity.** Parity 0.31.0 to 0.32.0. `yidam-core` gains a public field and a public
  function, so it moves from 0.22.0 to 0.23.0. The TypeScript and Python SDKs move from 0.18.0
  to 0.19.0.
- **CLI.** `edge-cycle` walks a group as one graph, and its rationale says so. The editor
  schema admits a group name.
- **Reports.** The graph report's edge `acyclic` is a boolean or a string.
- **MCP contract.** `licensed_edges` may return a string as `acyclic`. A client that read the
  field as a boolean meets a string, so this is a minor bump, 0.51.0 to 0.52.0.
- **The bump.** Minor for the CLI and for each SDK. No authored file has to change. Every
  `acyclic: true` and `acyclic: false` reads as it did.

## Amendment — the warehouse export says it (2026-12-21)

§5 left the warehouse export out because a loop does not change how a link table joins. It
changes whether a recursive query over one terminates, and #2381 asked for the export to say
so.

**1. `contract.json`.** A class table gains `acyclic`, one item per group the class declares
loop-free, in order of first declaration: `relationship`, `direction`, `targets`, and `groups`
when an entry names an acyclic group. It is placed as `cardinality` is (RFC-0072 §5): a group
spans link tables, and a path may cross its targets. The key is omitted when the class
declares nothing, and it is read with `serde(default)`, so `format_version` stays 1.

**2. What it promises.** The links the declaring class's group covers, as §3 says which links
are walked. A corpus that reads another through a role writes rows the declaring class did not
author, and the declaration does not cover them.

**3. Evolution.** Removing a group's declaration is breaking, refused unless `--allow-breaking`
is passed, as RFC-0072 §7 refuses a lost bound. Adding one, or changing the group a
declaration names, is not compared.

**4. TextQL.** `## Links` gains a Loop-free column on a class that declares one, as it gains a
Bound column for a bound. A page whose class declares neither is unchanged.

## Amendment — an order is read from its ends, and not listed (2026-12-22)

§5 left a topological order out, and first called it "a query, not a check". No query could
answer it. #2384 asked whether a relationship declared acyclic is reason to revisit RFC-0018's
refusal of transitive closure for that one question. Three options were offered: a query form
such as `unit[order:requires]`, a command such as `yidam order`, or declining. **It was
declined.** This records why, and what a reader does instead.

**1. What the declaration does settle.** RFC-0018 refused an unbounded closure because it has
no honest bound. Over a relationship with no loop, the bound is the corpus: an order names each
node once. So that reason does not hold here, and it is not the reason for declining.

**2. The two questions asked most need no closure.** RFC-0084 lets a step filter on how many
links a node has. #2384 did not consider it.

| Question | Query |
|---|---|
| Which unit can be taken first? | `unit[#requires=0]` |
| Which wording is current? | `section[#^amends=0]` |

The first is every unit that requires nothing. The second is every section that nothing amends.
Each reads one node's own links, so neither walks a chain. A set of nodes with no loop always
has both ends, so `edge-cycle` is what makes the answers complete. In a loop, no node is an
end: its nodes are missing from the answer, and `edge-cycle` is what names them.

- **Ties and disconnected nodes** are all in the answer, in corpus order. `query` prints 50 by
  default, and `--limit <n>` raises that. Two units that require nothing are two places to
  start, and the answer says so.
- **Direction** is written by the reader. `#rel` counts the links a node writes and `#^rel`
  the links that reach it. Which end the declaration sits on changes neither count.
- **A group** is a conjunction: `unit[#requires=0, #builds-on=0]`.
- **One section among many** takes a second step. `query --paths` from a current wording to
  the section shows the chain between them, or says at what depth one exists.

**3. A list would answer the second question worse.** A rulebook has one chain for each section
that was amended. One order over all of them interleaves the chains, and its last node is the
current wording of only one.

**4. A list says more than the corpus does.** The links state a partial order. Most pairs of
units have no order between them. A single list has to put one first, and corpus order, the
obvious tie-break, is the order of file names. Printed as a reading order, that is a claim
nobody wrote.

**5. The sort needs nothing only the CLI knows.** `yidam graph --format json` holds every node,
every resolved link and every `acyclic` declaration. RFC-0018 draws the line there: the CLI
computes verdicts, and a client computes affordances. The verdict is whether an order exists,
and `edge-cycle` gives it. This lists one valid order, each unit after all it requires:

```sh
yidam graph --format json | jq -r '
  .nodes[] | select(.class == "unit") | .node as $n
  | "\($n) \($n)",
    (.links[] | select(.relationship == "requires" and .exists) | "\(.resolved) \($n)")
' | tsort
```

The `$n $n` pair keeps a unit that has no links in the list. `tsort` chooses among ties, so the
choice is visibly the tool's. Run `yidam lint` first. On a loop `tsort` still prints a list
beside its warning, and some versions exit 0.

**6. The cost accepted.** A client that has only the MCP tools has no graph report, so it gets
the two ends and not the sequence. A reader without `jq` and `tsort` writes the sort.

**7. What would reopen this.** A workflow that needs the whole sequence often, or a client that
needs it over MCP. The command is then the better option of the two. A step's brackets hold
filters, and an order is not one. It would be refused on a live loop by walking the links
itself, since a finding can sit in the lint baseline.

No behaviour changes, so no version moves. `yidam/cli/tests/suite/acyclic_ends.rs` holds the
queries above to their answers, over ties, disconnected nodes, a group and a loop.
