# Test harness

The harness tests the yidam bootstrap and compares runs across model versions. It is
experimental and not a gate (#946). The committed results hold one scenario, one model and one
run, which is too little to detect a regression. CI runs the harness crate's own unit tests
and never runs the model evaluation. Treat a result as a sample, not as evidence that the
bootstrap is unchanged.

Two agents take part in a run today:

| Agent | Role | Model |
|-------|------|-------|
| **Bootstrap** | The thing under test — runs the bootstrap skill | Varies (test matrix dimension) |
| **Judge** | Reads repo state and scores it against the rubric | Fixed (Opus — stable scorer) |

A third agent, a domain owner that answers the bootstrap's ontology questions, is a design
that is not built. The harness inlines the scenario into the bootstrap's prompt instead, so the
bootstrap has nobody to interrogate and the Q1 clarifying-question criterion cannot be
measured. The judge runs only when scoring is requested.

The full description lives in
[`yidam/tests/HARNESS.md`](https://github.com/goedelsoup/yidam/blob/main/yidam/tests/HARNESS.md).

## Scenario schema

Scenarios drive test runs:

```yaml
id: <kebab-case>
domain: <one-line domain description>
central_question: <the question this repo exists to investigate>
seed_concepts:
  - name: <string>
    hint: <one-sentence anchor>
good_bootstrap_looks_like: <1–2 sentences describing a successful result>
```

## Snapshot path

```
tests/results/<id>/<model>/<YYYY-MM-DD>/
  structural.json
  quality.json
  commits.tsv
  genesis.msg
```
