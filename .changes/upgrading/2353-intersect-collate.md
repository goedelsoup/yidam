### `yidam intersect collate` reads one role against many corpora

**`intersect collate <name>` prints one table, a row per norm and a column per seat (#2353).**
A collation is a file under `.yidam/intersections/` with `[template]` and `[[seats]]`.
Each seat names a corpus and gives its own `classes`, `properties` and `relationships`.
Each column is what `intersect run` would say of that seat alone.
A norm a seat cannot be asked is `unaligned` there, and is never counted as zero.
A seat that cannot be read is withheld by name, and the run exits non-zero.
`intersect check` reads every collation beside the bindings.
`intersect run` refuses a collation, and `intersect collate` refuses a binding.
A degree predicate over an unbound relationship now leaves a norm `unaligned`, not `partial`.
See [RFC-0086](rfcs/0086-a-role-is-read-against-many-subjects.md).
Nothing is owed on upgrade.
