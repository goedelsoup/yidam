# Ontology-Anchored Path Resolution: Reducing Traversal Cost in AI Goal Systems

**Status** — Research draft with a worked example and a synthetic baseline. The
comparison on held-out corpora remains open.

## Thesis

Which gage measures the reach immediately below the dam? In the streamflow example,
one typed edge answers the question once the reader identifies the reach. Two reaches
have that edge. Picking the wrong one yields a plausible answer at exactly the same
cost in hops.

We hypothesize that typed paths improve evidence recall at a fixed reading budget
when the entry node is identifiable and the relations select few neighbors. We test
that claim against ranked retrieval. A separate comparison with reading the entire
corpus measures how much material a correct class filter can exclude. Neither
comparison alone establishes savings in latency, energy or money.

---

## Paper sections

| # | Title | Status |
|---|-------|--------|
| 1 | [The traversal problem](notes/traversal-cost.md) | research notes |
| 2 | [Ontology and corpus networks as maps](notes/ontology-maps.md) | research notes |
| 3 | [Focused scan as the fallback regime](notes/focused-scan.md) | research notes |
| 4 | [System architecture: yidam as case study](notes/yidam-case.md) | drafted |
| 5 | [Efficiency analysis and implications](notes/efficiency.md) | research notes |

Evidence and open tests: [outline.md](outline.md)

---

## How to read the evidence

The [case study](notes/yidam-case.md) traces a failure in the committed goal set.
The [efficiency analysis](notes/efficiency.md) reports a scaling run and separates
the assumptions of the generator from the proposed test on authored corpora.
[RFC-0018](../../rfcs/0018-query-surface.md) describes the query language.

## Key terms

**Path traversal** — the process by which an agent moves from a user's stated goal to a set
of relevant nodes and documents. Encompasses retrieval, search, graph walk, and long-context
reasoning over candidate material.

**Ontological anchor** — a mapping from a user's goal (expressed in natural language) to a
node in a formal ontology or structured corpus. Once anchored, traversal proceeds along typed
edges rather than by similarity.

**Focused scan** — a retrieval operation whose candidate set is constrained by ontological
context to a subset of the full corpus; contrasted with blind scan (no ontological context)
and full lookup (traversal replaces retrieval entirely).

**Corpus network** — a connected body of knowledge nodes with typed, directional edges,
maintained with provenance. Distinguished from a document corpus by the presence of explicit
structure.
