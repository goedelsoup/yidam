# Scenarios

Each scenario seeds the domain owner agent with enough context to answer the bootstrap's
interrogation loop believably, without pre-cooking the ontology.

## The scenarios

| Scenario | Domain | What it tests that the others do not |
|---|---|---|
| [`causal-inference`](causal-inference.md) | A formal, applied science | A domain of concepts and no records: nothing in it needs sourcing, so the test is whether the distinctions of the field (estimand, identification, estimator) survive as separate nodes. |
| [`statute-amendment-history`](statute-amendment-history.md) | Acts of the UK Parliament, over time | Time as structure. The same provision says different things on different dates, so the test is whether amendment and commencement are nodes with their own dates, and the wording on a date is derived rather than stored. |
| [`excavation-stratigraphy`](excavation-stratigraphy.md) | One archaeological excavation | Observation against inference, with no data supplied. The ground a record describes no longer exists, so the test is whether the order of formation is derived from observed relations and whether the bootstrap declines to invent contexts, finds and lab references. |

`statute-amendment-history` and `excavation-stratigraphy` share a domain with none of the seed
sets in [`samudaya/examples/`](../../../samudaya/examples/). The nearest is `museum-provenance`,
which also turns on documents and gaps in a record, but there the object survives and the record
is of its transfers; here the record is the only trace of what was observed.

A scenario is held to what the judge can read: the corpus, the commit subjects and the genesis
message. A criterion about a decision record (`.yidam/decisions/`) cannot fail, because the judge
is not shown that directory, so `good_bootstrap_looks_like` is written in terms of corpus nodes
and the genesis message.

## Schema

```yaml
---
id: <kebab-case, stable — renaming breaks result history>
domain: <one-line domain description>
central_question: <the question this repo exists to investigate>
seed_concepts:
  - name: <concept name>
    hint: <one sentence — enough for the domain owner to elaborate on, not a definition>
good_bootstrap_looks_like: <1-2 sentences describing what a successful bootstrap produces>
---
```

Hints should be genuinely sparse. The domain owner uses them as anchors, not scripts.
If a hint answers the question a good bootstrap agent would ask, it is too detailed.

For the harness-side contract (Rust struct, validation rules, snapshot paths), see
[tests/harness/SCENARIO.md](../harness/SCENARIO.md).
