### `intersect collate --land` commits the table, and a collation is a cluster step

**`intersect collate <name> --land` commits `.yidam/runs/intersect/<name>/record.json` (#2355).**
The record names the template and every seat at its pin, and holds a row per cell.
The `[[derive.records]]` mapping a binding's record uses holds this one too.
One unpinned seat refuses the whole landing, and so does a withheld column or cell.
To land the other columns, take the seat out of the collation file and commit that.
`cluster workflow` adds each collation as a step, with one pod per seat before it.
`cluster step intersect/<name>` takes `--seat` and `--columns` for those pods.
See the Phase 6 amendment to [RFC-0086](rfcs/0086-a-role-is-read-against-many-subjects.md).
Nothing is owed on upgrade.
