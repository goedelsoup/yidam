# RFC-0089 — An edge declares it never loops

- **Status:** Implemented
- **Surface:** `check edge-cycle`
- **Track:** I72
- **Relates to:**
  - #2302, which this answers, and its epic #2313 (uses outside research).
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

- **The warehouse export.** `contract.json` and the TextQL pages carry no `acyclic`. A loop
  changes nothing about how a link table joins. It does change whether a recursive query over
  one terminates, and #2381 asks whether the export should say so.
- **A loop across relationships.** A loop that goes out by `requires` and back by `part-of` is
  not reported. Each declaration bounds its own relationship. #2382 asks how two could be
  declared one order without joining a relationship to its own inverse.
- **A topological order.** Nothing lists the order a loop-free relationship implies. A
  curriculum's reading order is not a check, and no query lists it either: RFC-0018 declines
  transitive closure. #2384 asks whether a relationship declared acyclic is reason to revisit
  that.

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
