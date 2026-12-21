### A relationship declared acyclic reaches the warehouse and TextQL exports

**`yidam export --format warehouse` writes the groups a class declares `acyclic:` into `contract.json` (#2381).**
A class table gains `acyclic`, one entry per group the class declares loop-free.
Each names the `relationship`, `direction` and `targets`, and the `groups` it names.
A table that declares none is written as before, and `format_version` stays 1.
No DDL changes.

**Removing `acyclic:` from a group is now refused as breaking.**
Pass `--allow-breaking` to write it to `ddl/<dialect>/breaking/<n>.sql` for review.
Adding it is not compared.

**`--format textql` adds a Loop-free column to Links where the class declares one.**
A recursive query over those link tables terminates.
A page whose class declares none is unchanged.
