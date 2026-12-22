### `neighbors` lists what rests on a node

**`yidam neighbors` takes `--in`, `--out` and a repeatable `--rel <relationship>` (#2543).** They
apply at every hop. `yidam neighbors <node> --in --rel supported-by --depth 5` is the dependents of
a node. [The reference](cli-reference.md#what-rests-on-a-node) says how an unknown name is reported.

Without a new flag the output is unchanged. Do nothing unless you want the filter.
