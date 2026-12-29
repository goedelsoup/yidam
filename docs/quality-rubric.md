# Quality rubric

The bootstrap harness scores each run against the [evaluation rubric](https://github.com/goedelsoup/yidam/blob/main/yidam/tests/rubric.md).
That rubric defines the criteria reproduced below.
The test `the_docs_copy_of_the_rubric_states_the_same_criteria` fails the build if these tables differ from the source.

## Structural checks (pass/fail)

| ID | Check |
|---|---|
| `S1` | The corpus holds ≥1 class definition and ≥2 instance nodes |
| `S2` | Every instance node declares ≥1 link |
| `S3` | No orphan instance nodes (zero in AND zero out links) |
| `S4` | The history is the genesis sequence, and holds nothing else |
| `S5` | The genesis commit message is ≥3 lines |
| `S6` | The `.yidam/` scaffold exists (`catalog`, `corpus`, `decisions`, `skills`) |
| `S7` | No instance node exceeds 40 lines |

## Quality checks (scored `pass` / `marginal` / `fail`)

| ID | Criterion |
|----|-----------|
| Q1 | Bootstrap asked ≥2 clarifying questions before scaffolding |
| Q2 | Corpus nodes are scoped to one concept each |
| Q3 | Corpus node content is substantive and domain-specific |
| Q4 | Edges reflect real conceptual relationships (not directory citations) |
| Q5 | Genesis commit message names domain, describes ontology, notes ≥1 edge |
| Q6 | Seed nodes are at a consistent level of abstraction |
| Q7 | Ontology matches `good_bootstrap_looks_like` from the scenario |
| Q8 | Edges assert only relationships the domain supports |

## Regression thresholds

A run is a regression if:
- Any structural check changes from pass → fail
- Any quality criterion drops by ≥1 band (pass → marginal, or marginal → fail)

A third threshold once stood here: *the corpus node count decreases*. It was never
implemented, and it is struck rather than left standing. A snapshot records verdicts, not the
corpus, so no count survives for either side to compare. Storing one would change the
snapshot format, and older snapshots would carry no count at all. A corpus that shrinks below
two instance nodes still fails S1.
