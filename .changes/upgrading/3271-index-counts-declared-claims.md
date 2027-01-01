### The corpus index counts the claims a class declares

**This affects a repository with a class that declares a property as `type: claim` (#3271).** The
`Claims` column of `yidam corpus-index` counted tags in a node's prose only. It now also counts those
properties. `yidam corpus-index --format json` and `yidam status` already did, so their numbers stay
the same.

The table in `.yidam/corpus/README.md` is committed, so it is out of date after the upgrade. Until you
refresh it, `yidam regen --check` fails in your checkout and in CI.

**What to do.** After the upgrade, look for a stale block:

```sh
yidam regen --check
```

If it names `.yidam/corpus/README.md`, refresh it and commit the result:

```sh
yidam regen --commit
```

Only numbers in the `Claims` column change for this reason. Run both commands with the new version:
0.39.0 writes the old numbers back.
