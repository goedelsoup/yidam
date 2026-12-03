### A class may declare its metrics, and an edge how many

**A class file may carry `metrics:`, and an edge may carry `cardinality:` (#1902, #1903).**
A metric names an `aggregate`, the `number` it is taken `over`, and the `string` it is grouped `by`.
A `cardinality` is `one`, `zero-or-one`, `one-or-more` or `many`.
Both are optional, so nothing is owed by an existing corpus.

Three checks judge the declarations.
`metric-declaration-invalid` and `edge-cardinality-invalid` are errors and gate.
`metric-sums-a-ratio` warns on a `sum` over a property whose `unit:` is a percent or ratio.
It does not gate.

`yidam migrate property` now rewrites a metric's `over:` and `by:` with the property.
`yidam migrate retype` refuses a change that would leave a metric invalid, and names the metric.

The SDKs read both keys: yidam-core 0.16.0, and the TypeScript and Python SDKs 0.13.0.
The parity suite is 0.26.0.
