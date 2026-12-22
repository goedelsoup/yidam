### `migrate` moves a property or an edge to another class

**`yidam migrate move-property` and `yidam migrate move-edge` (#2133).** Each moves the
declaration. Each value or link then goes to the instance of the new class its owner is linked with.

```sh
yidam migrate --dry-run move-property scene lineage band --assign birmingham=napalm-death
```

An owner linked with none, or with several, is refused until `--assign` names one. `--keep` leaves
those values and the declaration where they were, and lists the values.
