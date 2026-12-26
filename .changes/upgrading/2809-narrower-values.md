### `report.schema.json` lists only what each command prints

**No command prints anything different (#2809).** The schema listed values and fields that the
command could not print. It no longer does:

- `cluster ask`: `record.outcome` is never `missing` or `undeclared`.
- `cluster survey`: `record.peers[].outcome` is never `answered` or `empty`.
- `cluster gather`: `record.class` is always `epistemic`, and `record.outcome` is never `fresh`.
- `cluster status`: `runs[].gathers[].outcome` is never `landed` or `fresh`.
- `derive check`: `derivations[].findings[].severity` is never `warn`.
- `source check`: `pack_findings[].severity` is never `warn`.
- `vocabulary`: `subject.violations[].severity` is always `warn`.
- `dispatch`: `independence.value` is never `unrecorded`.
- `run`: `steps[].kind` is always `calculator`.
- `intersect diff`: each `reason` lists only the reasons its own list can give.
- `source add`: `fetched[].archived` and `fetched[].superseded` are always empty.

A type generated from the schema gets narrower. Code that matches one of these values may now
fail to compile, and that branch can be deleted.
