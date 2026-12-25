### Nineteen more reports are declared in the report schema

**No command prints anything different (#2747).** `report.schema.json` now declares what each of
these prints with `--format json`: `bench`, `cohort`, `dispatch`, `estimate`, `gather`, `migrate`,
`pack`, `query` and `run`. So does `phase` for `start`, `run` and `settle`. So does `cluster` for
`admit`, `ask`, `gather`, `land`, `pin`, `step` and `survey`.

Twelve fields that other commands already declared gained a shape, such as `corpus` and `withheld`.
**A type generated from the schema is now a union for each of them.** Code that reads one may have
to check which shape it has.
