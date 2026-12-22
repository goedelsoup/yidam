### `migrate` removes a property or an edge

**`yidam migrate remove-property` and `yidam migrate remove-edge` (#2133).** Each deletes the
declaration, and every value or link under it.

```sh
yidam migrate --dry-run remove-property criterion decidable
```

The dry run prints what it would delete. The migration record keeps its
source text under `removed:`.

**No `migrate` record is written over.** A second run of one migration writes its own record and
decision, ending `-2`.

**`migrate` refuses to run after one that stopped partway.** The refusal names the record marked
`unfinished: true` and says how to undo it. A record in `.yidam/migrations/` that does not parse is
refused too: repair it, or restore it from git.
