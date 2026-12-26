### `report.schema.json` declares what `diff`, `lint --bless` and `lint --init-baseline` print

**No command prints anything different (#2790).** The schema now declares ten nested fields that
it left out:

- `status` and `claims_changed`, in each row of `nodes` that `diff` prints.
- `status`, `from`, `relationship`, `to` and `claims_changed`, in each row of its `edges`.
- `path`, `recorded_violations` and `wrote`, in the `blessed` object. Both
  `lint --bless` and `lint --init-baseline` print it.

A type generated from the schema gains these fields. `edges` was an array of unknown values, and
`blessed` an object with no fields.
