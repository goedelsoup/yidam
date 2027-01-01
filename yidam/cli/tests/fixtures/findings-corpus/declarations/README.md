A deliberately broken lint positive-case fixture for `yidam/cli/tests/suite/findings_corpus.rs`; never an example. Each file below is broken for one reason, and the check it reports is the one named.

| File | Check it is the positive case for |
| --- | --- |
| `.yidam/corpus/list-declaration-invalid.ont.yml` | `list-declaration-invalid` |
| `.yidam/corpus/property-type-unknown.ont.yml` | `property-type-unknown` |
| `.yidam/corpus/metric-declaration-invalid.ont.yml` | `metric-declaration-invalid` |
| `.yidam/corpus/alias-declaration-invalid.ont.yml` | `alias-declaration-invalid` |
| `.yidam/corpus/alias-collides.ont.yml` | `alias-collides` |
| `.yidam/corpus/metric-sums-a-ratio.ont.yml` | `metric-sums-a-ratio` |
| `.yidam/corpus/edge-cardinality-invalid.ont.yml` | `edge-cardinality-invalid` |
| `.yidam/corpus/edge-qualifier-invalid.ont.yml` | `edge-qualifier-invalid` |
| `.yidam/corpus/edge-target-not-a-string.ont.yml` | `edge-target-not-a-string` |
| `.yidam/corpus/edge-target-unknown-class.ont.yml` | `edge-target-unknown-class` |
| `.yidam/corpus/report/unlicensed-edge.yml` | `unlicensed-edge` |
| `.yidam/corpus/concept/edge-target-class.yml` | `edge-target-class` |
| `.yidam/corpus/report/edge-cardinality-exceeded.yml` | `edge-cardinality-exceeded` |
| `.yidam/corpus/report/edge-cardinality-unmet.yml` | `edge-cardinality-unmet` |
| `.yidam/corpus/report/edge-qualifier-value.yml` | `edge-qualifier-value` |
| `.yidam/corpus/unit/edge-cycle.yml` | `edge-cycle` |
| `.yidam/corpus/tenure/interval-overlap.yml` | `interval-overlap` |
| `.yidam/corpus/office/interval-gap.yml` | `interval-gap` |
| `.yidam/corpus/concept/claim-tag-malformed.yml` | `claim-tag-malformed` |
| `.yidam/corpus/class-claim-uncounted.ont.yml` | `class-claim-uncounted` |
| `.yidam/corpus/class-asserts-purpose.ont.yml` | `class-asserts-purpose` |
| `.yidam/policy/record.rego` | `policy-override` |
| `.yidam/corpus/foundational-field-misspelled.ont.yml` | `foundational-field-misspelled` |
| `.yidam/corpus/foundational-type-malformed.ont.yml` | `foundational-type-malformed` |
| `.yidam/catalog/table-declaration-invalid.md` | `table-declaration-invalid` |
| `sources/traversal-steps.tsv` (declared by `.yidam/catalog/table-shape.md`) | `table-shape` |
| `sources/step-owners.tsv` (declared by `.yidam/catalog/table-ref-unresolved.md`) | `table-ref-unresolved` |

Everything else (the `concept`, `report`, `office` and `tenure` classes and their other instances) is the clean scaffolding the broken files need. There are no incidental findings.
