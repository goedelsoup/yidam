# Section 4 notes: yidam as case study

## Two questions share one mistake

The first two [committed goals](../../../../examples/streamflow/.yidam/bench/goals.yml)
ask for the gage below the dam and the concepts computed from its record.
Both use the same description of the starting reach. Follow measured-by
once, then sources-from once more for the second question.

| Entry | Gage after one hop | Concepts after two hops |
|---|---|---|
| [tailwater](../../../../examples/streamflow/.yidam/corpus/reach/tailwater.yml) | [canyon-outlet](../../../../examples/streamflow/.yidam/corpus/gage/canyon-outlet.yml) | hydropeaking, low-flow |
| [lower-canyon](../../../../examples/streamflow/.yidam/corpus/reach/lower-canyon.yml) | [valley-bridge](../../../../examples/streamflow/.yidam/corpus/gage/valley-bridge.yml) | base-flow-separation |

The first row matches both expected sets. The [earlier ranking](../outline.md#earlier-streamflow-run)
selected the second row. Both paths are valid and neither wrong result is empty.
Returning the union of both rows gives full recall but precision of 1/2 for
gages and 2/3 for concepts. This is a hand trace of the fixture with no
reranking or truncation. It does not reproduce the original embedding scores.

## What the walk costs

The [graph contract](../../../../yidam/prelude/GRAPH.md#edges) defines typed
edges in `links:`. Prose citations alone do not populate that adjacency.
A catalog link can locate a source record, though checking the underlying
claim still requires reading the source.

The [query engine](../../../inside-a-query.md) can load a working tree or
use a server snapshot. Record which one supplied the graph. Counting two
hops alone hides the cost of loading files on a fresh invocation. Semantic
retrieval can also precede the first hop when the goal supplies a paraphrase.

## Other design hypotheses

The following design notes concern reuse and governance. The streamflow
comparison measures neither effect.

### 4. Prelude domain functions as pure lookup

Source: `yidam/domains/README.md`, domain directories

The prelude ships pure, deterministic, cross-language functions for:

| Domain | Representative functions |
|--------|--------------------------|
| causal | `ate`, `confounding_score` |
| graph-metrics | `degree_centrality`, `density` |
| graph-topology | `clustering_coefficient`, `connected_components` |
| information-theory | `entropy`, `kl_divergence` |
| similarity | `cosine`, `jaccard`, `edit_distance` |
| statistics | `mean`, `variance`, `pearson_correlation`, `z_score` |
| finance | `present_value`, `future_value`, `sharpe_ratio`, `simple_interest` |
| economics | `gdp_expenditure`, `opportunity_cost`, `price_elasticity` |
| energy | `kinetic_energy`, `potential_energy`, `power`, `efficiency` |
| geodesics | `haversine_km`, `bearing_deg`, `central_angle_deg` |
| hydrology | `manning_velocity`, `rational_product`, `return_period` |
| set-theory | `union`, `intersection`, `difference`, `is_subset` |
| group-theory | `modular_add`, `modular_mul`, `additive_order` |
| trade | `tariff_revenue`, `terms_of_trade`, `trade_balance`, `revealed_comparative_advantage` |

For an agent working in a domain covered by this library, domain math is a function call —
not a retrieval operation. The agent does not need to search for "how to compute entropy" or
"what is the formula for haversine distance." It invokes the function. This is the
purest case of lookup replacing scan.

The parity discipline (Rust as reference, TypeScript and Python verified against it by
fixture) ensures the lookup is correct across the languages an agent might use.

### 5. Commit classification preserves traversal structure over time

Source: `yidam/prelude/GRAPH.md`, `docs/what-yidam-is.md`

> **Epistemic commits** add or revise understanding.
> **Operational commits** advance the corpus through pipeline work.

A corpus that grows without classification becomes harder to traverse over time because
the history of a concept — how it arose, what it displaced, what prompted revision — is
buried in undifferentiated commit noise. The distinction between epistemic and operational
commits is a structural choice that keeps the knowledge history navigable.

For the traversal paper: this is evidence that the design explicitly models and maintains
the navigability of the knowledge graph over time, not just at a point in time. A graph
that is navigable today but becomes opaque as it grows is not a solution to the traversal
problem — it is a deferral.

### 6. Sangha and rigpa: traversal across collective positions

Source: `yidam/prelude/GRAPH.md`, `yidam/prelude/SCRIPTURE.md`

> `refs/heads/ma/<elector>` — individual positions
> `refs/heads/rigpa/<evolution>` — settled collective understanding

When multiple agents contribute to a corpus, the risk is divergence: the same concept is
represented differently by different contributors, and an agent traversing the graph
encounters contradictory nodes without a clear resolution path. The sangha resolution
protocol produces `rigpa` branches — settled, named states of collective understanding.

For the traversal paper: this is a governance mechanism that preserves graph coherence
under multi-agent contribution. Coherence is a precondition for the traversal model — a
graph where the same concept is represented at multiple incompatible nodes requires scan
to reconcile, defeating the lookup advantage. The rigpa mechanism prevents this by making
collective synthesis a first-class operation.
