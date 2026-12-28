### `yidam migrate retire` names the goals it strands

**`retire` now names each goal with a step at a class it deletes (#3023).** The goal is in
`.yidam/bench/goals.yml`, and its `anchored` query cannot run once the class is gone. A query whose hop
ends at the class is one of these. Before, the report did not say so.

- **No query is rewritten.** The report names each goal and gives the reason.
- In `--format json` a named goal is a row of `unhandled`. There is no new field.

**What to do.** Run `yidam bench` once if you retired a class before. It names each query the ontology
rejects.
