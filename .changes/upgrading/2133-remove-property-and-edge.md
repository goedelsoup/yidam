### `migrate` removes a property or an edge

**`yidam migrate remove-property` and `yidam migrate remove-edge` (#2133).** Each deletes the
declaration, and every value or link under it.

```sh
yidam migrate --dry-run remove-property criterion decidable
```

The dry run prints what it would delete. The migration record keeps it under `removed:`.
