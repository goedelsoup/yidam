# RFC-0084 — A step counts its links

- **Status:** Implemented
- **Track:** I67
- **Relates to:**
  - #2298, which this answers.
  - #2313 (parent epic, uses outside research).
  - RFC-0018 (the query surface). Its third exclusion declines aggregation. This RFC amends
    that exclusion for one count, and leaves the other six as they are.
  - RFC-0072 (an edge declares how many). Its bound and this predicate count the same thing:
    distinct nodes at the other end of one relationship, read in one direction.
  - RFC-0079 (rules read another corpus through a role). A `measures` rule can count links
    too. Alternatives says why that is not the route here.
- **Versioning layers touched:**
  - **CLI.** A new predicate form in the query language. `query`, `pack` and `estimate` share
    the grammar, so all three take it. `retrieve --where` refuses it.
  - **MCP contract.** A minor bump. The `query` tool's input is still one string. The
    predicate rides on `steps[].predicates` as it was written, so no output schema changes.
  - **Reports, SDKs, class schema, prelude.** None.
- **Downstream reference case:**
  - `examples/journalism`, whose walkthrough asks which findings rest on one source.

## Summary

A step may filter on how many distinct nodes it links to. `finding[#supported-by=1]` is every
finding that one document supports. `document[#^supported-by>=2]` is every document that two
or more findings rest on. The count takes `=`, `!=`, `<`, `<=`, `>` and `>=` against a whole
number, and nothing else.

## Problem

The journalism walkthrough opens on one question: which findings would collapse if one source
were wrong. Before this RFC, the corpus answered it one finding at a time (at 483a2e37):

- `docs/walkthroughs/investigative-journalism.md:115-158` asks four queries, two per finding.
  Each finding is anchored by a keyword in its own text.
- A reader learns that a finding has one source by reading `1 result(s)` off the first line.
- In a corpus of three hundred findings, that is three hundred queries, or a script over
  `--format json`. A newsroom asks it before every publication.

Two things stood in the way.

**The walk keeps no pairs.** `yidam/cli/src/cmd/query/exec.rs` replaces the set it walks from
with the set it lands on, hop by hop. Which node reached which is gone by the next hop. The
report carries `reached` and `followed`, which are per-step totals.

**RFC-0018 declined aggregation.** Its reasons, at `docs/rfcs/0018-query-surface.md:778-779`:
*"The report carries the counts, so an aggregate would be a second way to compute a number
that is already in the payload."* That is true of a step's total. It is not true of a node's
degree. No field in any report held how many documents one finding rests on.

One part of the codebase did count a node's links. RFC-0072's `edge-cardinality-exceeded`
and `edge-cardinality-unmet` count distinct nodes per instance, per relationship and
direction (`yidam/cli/src/cmd/lint/checks/bounds.rs`). That count was only reachable through
a bound a class declares, and it reported only the instances that broke the bound.

## Proposal

### 1. The spelling

A degree predicate sits inside a step's brackets, beside property predicates, and starts with
`#`:

| Written | Counts |
|---|---|
| `#rel` | the distinct nodes this node links to over `rel` |
| `#^rel` | the distinct nodes that link to this node over `rel` |

It combines with other predicates by comma, which is **and**, as every predicate does:
`finding[#supported-by=1, status=open]`.

`#` cannot start a property name, so the parser never has to guess. A hop's own spelling,
`-rel->`, cannot go inside the brackets: `<` and `>` are already operators there. `^` was
chosen for the backward count because it is neither an operator nor a character a property
name may hold.

The relationship must be written as an identifier. A hop can hold more, because its arrows
mark where the name ends. Inside a predicate, the first operator character ends the name.

### 2. What it counts

The count is of **distinct nodes**, of any class, at the other end of one relationship in one
direction. Two links from one finding to one document count once. This is RFC-0072's rule, so
the degree a query filters on and the bound a class declares are the same number.

The links are the ones the walk itself reads. A link to a file that is not there does not
count, just as a hop does not walk it.

A node with no links over the relationship has a count of zero. Every node has a count, so a
count is never absent.

### 3. What it refuses

At parse time:

- `~`, `?`, and the or-absent `?` after an operator. Every node has a count, and a count is
  not text.
- An operand that is not a whole number, such as `one`, `-1` or `1.5`.
- A relationship that is not an identifier.

At check time, a degree is the hop it counts, checked as one. `class[#rel=1]` is checked as
`class -rel-> *`, and `class[#^rel=1]` as `class <-rel- *`. A relationship that an
`exhaustive` class does not declare is `unlicensed-hop`. It is not a count that is zero by
construction and looks like a finding. On a `*` step, a degree narrows to the classes it can
be asked of, the same way a property predicate does.

A backward count is checked from every class, since any of them may author the link. Once one
class declares the relationship toward the counted class, the others' silence is not news, and
the `undeclared-relationship` warning is not repeated for them.

`retrieve --where` and the MCP `bound` path refuse a degree. They filter nodes without their
links, so every count would read zero.

### 4. Where it runs

The executor builds a count once per query, from the edge list the walk already reads, and
compares it as a `number`. A degree filters the entry step and any step the walk lands on.

### 5. The amendment to RFC-0018

RFC-0018's third exclusion stands for totals, `group by` and `count` over a result. This RFC
adds one thing that exclusion did not foresee: a per-node count used as a filter. It is in no
report. It is not a second way to compute a number already in the payload.

The answer is still a set of nodes and their names. A reader who asks which findings rest on
one source gets the findings, not a number.

## What this does not touch

- **Joins.** The walkthrough's second fact is that the one source came from the finding's own
  subject. That needs `obtained-from` to equal `about`, which is a join, and RFC-0018's first
  exclusion still declines it. The walkthrough asks it with one more hop from the finding the
  count names.
- **Edge cardinality.** RFC-0072's four words stay four words. No class gains a numeric floor.
- **Counting by target class.** `#supported-by` counts every node at the other end, whatever
  its class. RFC-0072 groups by relationship and direction too, not by target.
- **Cost.** A degree is read from an index the walk builds anyway. It adds to no step's
  `edges_walked`.

## Migration & compatibility

The change is additive. No query that parsed before parses differently: `#` could not start a
predicate. The MCP contract gets a minor bump, and the `query` tool's notes describe the new
form. No upgrade note is needed, because no working setup behaves differently.

## Alternatives considered

1. **A numeric floor on cardinality.** A class would declare `min: 2`, and
   `edge-cardinality-unmet` would list the findings with fewer than two sources. This is a
   standing rule, and the question in #2298 is asked when someone wants it. A newsroom may
   publish a single-source finding on purpose. RFC-0072 also chose words over numbers
   (`docs/rfcs/0072-an-edge-declares-how-many.md:280-281`): its survey of 843 edges found no
   bound other than zero, one or unbounded. This RFC reopens neither.
2. **A `measures` rule** (RFC-0079). A gluon script can count a node's links, and the
   `holdings` norm does. But a rule runs between two corpora through a role and a binding, it
   needs the `calculators-gluon` feature, and its nodes arrive as tokens rather than names. A
   corpus should not need a rule pack to ask a question about itself.
3. **Decline.** The issue's fourth route was that the per-finding query is the honest form,
   because a count means something only beside the names. The degree predicate keeps that: it
   returns the names. What it removes is a query per node.
4. **A count suffix on a hop**, such as `finding -supported-by->{1} document`. It would read
   as the walk, but it filters the step before the hop, not the one after it, so it reads as
   the wrong step. It would also need a new output field on `hop`.
5. **Refuse `=0`.** RFC-0018's fourth exclusion declines negation over paths, because
   `orphan-out` already answers "reaches nothing". `#rel=0` asks a narrower question, about one
   relationship. `orphan-out` asks about every relationship. It is allowed, and open question 1
   asks whether that was right.

## Open questions

1. **Should `#rel=0` be refused?** It overlaps `orphan-out` for a node with one relationship.
   Nothing in a shipped example needs it yet.
2. **Should a count name a target class?** `#supported-by:document=1` would count only
   documents. No shipped corpus authors one relationship toward two classes on a path that
   asks this question.
3. **Should a degree charge its links to `cost`?** A benchmark that compares an anchored query
   with a full scan (#264) would see a degree as free.
