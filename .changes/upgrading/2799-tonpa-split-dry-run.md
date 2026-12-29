### `yidam tonpa split --dry-run` reports what a cut would cross

**Nothing to do (#2799).** This is a new subcommand, and it writes nothing.

```sh
yidam tonpa split --dry-run parameter --as dependent
```

It names the classes a split would move to a new corpus. It reports the nodes that move, and the
edges that cross by relationship and by direction. It reports the catalog entries cited from both
sides. It lists the class edge declarations, decision records, skills, bench sets and bindings
that name the other side. Last, it says which corpus would hold the seams, and how many edges
that corpus would rewrite.

`--as dependent` or `--as dependency` is required. `--format json` puts the report under `cut`.

The command is experimental, so a minor release may change it. Without `--dry-run` it is refused:
nothing here moves a file yet. [`tonpa split`](cli-reference.md#tonpa-split) has the rest.
