### `migrate` splits, merges and retires a class

**`yidam migrate split`, `yidam migrate merge` and `yidam migrate retire` (#2133).** An instance that
changes class moves to its new directory, keeps its age, and every link to it is respelled.

```sh
yidam migrate --dry-run split reach canyon lower-canyon
yidam migrate --dry-run merge canyon reach
yidam migrate --dry-run retire canyon
```

A merge or a retire keeps the source text of each deleted declaration in the migration record,
under `removed:`.
