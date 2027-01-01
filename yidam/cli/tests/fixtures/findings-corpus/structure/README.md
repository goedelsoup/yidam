# structure

A lint positive-case fixture for `yidam/cli/tests/suite/findings_corpus.rs`: every file below is broken on purpose, and none of it is an example to copy.

| File | Positive case for |
|---|---|
| `.yidam/corpus/concept/malformed-yaml.yml` | `malformed-yaml` |
| `.yidam/corpus/concept/findings-malformed.yml` | `findings-malformed` |
| `.yidam/corpus/concept/file-not-read.yaml` | `file-not-read` (the walks read `.yml`) |
| `.yidam/corpus/concept/missing-class.yml` | `missing-class` |
| `.yidam/corpus/concept/unknown-class.yml` | `unknown-class` |
| `.yidam/corpus/concept/class-directory-mismatch.yml` | `class-directory-mismatch` |
| `.yidam/corpus/concept/orphan-out.yml` | `orphan-out` |
| `.yidam/corpus/concept/orphan-in.yml` | `orphan-in` |
| `.yidam/corpus/measure/only-instance-of.yml` | `only-instance-of` |
| `.yidam/corpus/concept/dangling-edge.yml` | `dangling-edge` |
| `.yidam/corpus/concept/edge-leaves-the-corpus.yml` | `edge-leaves-the-corpus` (its target is this file) |
| `.yidam/corpus/concept/undeclared-property.yml` | `undeclared-property` |
| `.yidam/corpus/measure/missing-property.yml` | `missing-property` |
| `.yidam/corpus/concept/edge-key-undeclared.yml` | `edge-key-undeclared` |
| `.yidam/corpus/concept/node-too-long.yml` | `node-too-long` |
| `.yidam/corpus/concept/node-too-many-passages.yml` | `node-too-many-passages` |
| `.yidam/corpus/concept/property-type.yml` | `property-type` |
| `.yidam/corpus/device.ont.yml` | `unimplemented-class` |
| `.yidam/corpus/concept/Name_Not_A_Slug.yml` | `name-not-a-slug` |
| `.yidam/corpus/concept/reference-not-in-the-grammar.yml` | `reference-not-in-the-grammar` |
| `.yidam/corpus/concept/reference-unresolved.yml` | `reference-unresolved` |
| `.yidam/corpus/concept/missing-label.yml` | `missing-label` |
| `.yidam/corpus/concept/missing-description.yml` | `missing-description` |
| `.yidam/corpus/concept/label-shared-a.yml`, `label-shared-b.yml` | `label-shared` (one finding on each) |
| `.yidam/corpus/gauge.ont.yml`, `measure.ont.yml` | `class-shape-shared` (one finding on each) |
| `.yidam/corpus/concept/claim-property-undeclared.yml` | `claim-property-undeclared` |
| `.yidam/bench/questions.yml` | `question-set-malformed` |

The clean scaffolding is `concept.ont.yml` (which declares `max_lines: 3` and two optional properties), `concept/traversal.yml`, and `concept/retrieval.yml`, a hub that links every concept except `orphan-in.yml` so that `orphan-in` fires on that node alone. `only-instance-of` lives under `measure/` because `concept` authors only an edge to itself, which makes it a sink class whose instances are exempt. `measure.ont.yml` is a real class for `missing-property` and also one half of the `class-shape-shared` pair, so it carries that finding too. There are no other incidental findings.
