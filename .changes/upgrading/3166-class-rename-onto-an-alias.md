### `migrate class` onto an alias drops that alias, or is refused

**Nothing to change (#3166).** It matters only if your classes declare `aliases:`.

`yidam migrate class gage station` did not read `aliases:`. Where `gage` declared `station` as an
alias, the renamed class then listed its own name, and `alias-declaration-invalid` failed.

The rename now drops that alias. The plan and the report both say so, and the migration record
keeps the entry. The old name is not added as an alias, because every reference is rewritten.

Where another class declares the new name as an alias, the rename is now refused. The refusal names
that class. Remove the alias there first, or choose another name.

Names are compared as `yidam lint` compares them, so case and punctuation make no difference. An
`aliases:` list in brackets over several lines cannot be edited, and is also a refusal.
