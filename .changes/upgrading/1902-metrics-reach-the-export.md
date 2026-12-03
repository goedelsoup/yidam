### A class's metrics and an edge's bound reach the warehouse and TextQL exports

**`yidam export --format warehouse` writes a class's `metrics:` and its edges' `cardinality:` into `contract.json` (#1902, #1903).**
A class table gains `metrics`, one entry per metric the class declares.
Each names its `aggregate`, `over` and `by`, the `unit` of its property, and its `description`.
The table also gains `cardinality`, one entry per edge the class declares with a bound.
Each names the `relationship`, `direction`, `targets` and the bound.
A table that declares neither is written as before, and `format_version` stays 1.
Neither key adds a column, so no DDL changes.
A metric or bound that `yidam lint` rejects is left out, and the export prints it as `not exported`.

**`--format textql` writes a Metrics section on each class page that has one.**
It follows Columns and says how two of a metric's figures combine.
Links gains a Bound column where the class declared a bound.
A page whose class declares neither is unchanged.

**Some later edits are now refused as breaking, as a removed column is.**
Removing a metric, or changing its `aggregate`, `over` or `by`, is refused.
A metric that becomes invalid reads as removed and is refused too.
Loosening a bound is refused: `one` to anything else, or `zero-or-one` to `one-or-more` or `many`.
So is `one-or-more` to `zero-or-one` or `many`, or removing any of those three.
Adding a metric, editing its description, or tightening a bound is not a change.
`--allow-breaking` records each under `ddl/bigquery/breaking/` with a reason and no statement.
BigQuery holds neither a metric nor a bound, so there is no statement to write.
