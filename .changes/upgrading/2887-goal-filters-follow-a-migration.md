### `migrate property` and `migrate value` rewrite the filters in `goals.yml`

**A goal's query follows a renamed property or value (#2887).** The change is made in the `anchored`
queries of `.yidam/bench/goals.yml`, at each step that names the class. Before, the query kept the
old name. `bench` then rejected it, or it matched nothing.

- **Some goals are only named.** A `*` step is at any class, so its filter is not rewritten. Nor is a
  value filter that would then select other values. The report names each such goal and says why.
- **Four more commands name goals.** They are `move-property`, `remove-property`, `retype` and
  `move-edge`. They rewrite no query.
- In `--format json` a named goal is a row of `unhandled`. There is no new field.

**What to do.** Run `yidam bench` once. A query that an earlier migration left behind is reported as
rejected. Correct it by hand.
