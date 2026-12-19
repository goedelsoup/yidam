### The index and catalog commands are subcommand groups

**`yidam index` and `yidam catalog` are groups, like `vault` and `source` (#2446).**
Each command keeps its arguments, and only the hyphen becomes a space.

| Was | Is |
|---|---|
| `index-build` | `index build` |
| `index-push` | `index push` |
| `index-verify` | `index verify` |
| `index-status` | `index status` |
| `catalog-audit` | `catalog audit` |
| `catalog-fetch` | `catalog fetch` |
| `catalog-extract` | `catalog extract` |
| `catalog-profile` | `catalog profile` |

The hyphenated names still run for this release, and `--help-all` no longer lists them.
Each one says on stderr what it is called now, and its report on stdout is unchanged.
The next release removes them, so move CI steps, mise tasks and scripts now.

The REGEN blocks keep their names, so `yidam regen index-status` still refreshes that block.
The built-in cluster steps also keep theirs, `catalog-fetch` and `catalog-extract`.

**`catalog-reconcile` is removed.** It has written nothing since an entry stopped storing `used-by:`.
A guard that still runs it fails now, so delete that step.
Its report field, `reconciled`, is gone from the report schema.
