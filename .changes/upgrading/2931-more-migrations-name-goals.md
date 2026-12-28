### More migrations name the goals they strand

**Five more `yidam migrate` steps name goals (#2931).** They are `remove-edge`, `edge`, `promote`, `split`
and `merge`. Each can leave the `anchored` query of a goal in `.yidam/bench/goals.yml` wrong. Before,
their reports did not say so.

- **No query is rewritten.** The report names each goal and gives the reason.
- **`split` and `merge` name each goal with a step at a class whose instances changed.** Such a query can
  still be right. Read it and decide.
- In `--format json` a named goal is a row of `unhandled`. There is no new field.

**What to do.** Run `yidam bench` once if you ran one of these steps before. It reports a query the
ontology now rejects. After a `split`, read the goals that name the class, because `bench` can still run
them.
