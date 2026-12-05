### `intersect run` can land its rows as a record

**`yidam intersect run <name> --land` commits the report's rows to `.yidam/runs/intersect/<name>/record.json` (#2124, RFC-0079).**
A plain run still writes nothing.

Each landed row names the binding, the rule files and the pins it rests on.
Landing is refused while a seat is a live path dependency, or while it differs from `HEAD`.

`[[derive.records]]` gains a `package` key, a relative pointer from a record to those packages.
`yidam derive check` then reports `derive-record-stale` once a pin, a named file or the subject has moved.

**What changes for you: nothing, until you land a record.**
An older CLI does not know `package`, and refuses a config that sets it.
Pin your CLI at this release before you commit that mapping.
