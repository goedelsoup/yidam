# Paper outline

## Section 1 — The traversal problem

[Separate search from reading](notes/traversal-cost.md). Compare exhaustive reading,
ranked retrieval and typed traversal on the same questions. Count the work of
forming the query even when the benchmark supplies it for free.

## Section 2 — Ontology and corpus networks as maps

[Identify the entry node and relation](notes/ontology-maps.md). Measure how often
a paraphrase selects the right entity and how often the authored graph supports
the requested path. Include unreachable answers in the denominator.

## Section 3 — Focused scan as the fallback regime

[Test selective widening](notes/focused-scan.md). Compare a single anchor with
multiple anchors and a class filter. Track lost answers alongside candidates saved.

## Section 4 — System architecture: yidam as case study

[Trace two streamflow goals](notes/yidam-case.md). Hold the relation sequence fixed
and vary the starting reach. Separate the cost of loading a graph from walking it.

## Section 5 — Efficiency analysis and implications

[Measure cost at matched quality](notes/efficiency.md). The generated comparison
estimates the benefit of knowing answer classes in advance. A held-out test must
charge for finding them and for recovering from mistakes.

### Earlier streamflow run

The original draft recorded the following results for the five comparable goals
in the [fixture](../../../examples/streamflow/.yidam/bench/goals.yml). The run
did not record a reproducible model and index snapshot here. Treat the scores as
historical observations.

- Mean precision was 60% anchored, 12% flat and 15% exhaustive. The anchored
  precision scores were 100%, 100%, 100%, 0% and 0%. The same two goals missed
  every expected node.
- Both misses used the same paraphrase. It scored lower-canyon at 0.59 and
  tailwater at 0.49. These are two consequences of one ranking error.
- The draft reported recovery at width two. Including the right result can
  still introduce false positives, as the case study shows. Keep width one as
  the original baseline and test widening separately.
- With eight nodes and a smallest class of two, a single correct class filter
  can narrow the fixture at most fourfold. The original 10–100× conjecture
  cannot be tested here.
