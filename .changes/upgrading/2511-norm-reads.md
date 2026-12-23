### A norm can list what its rule reads

**A role may name a `reads` property under `[norms]` (#2511).** A norm then lists there the role
properties its `judges` module or `measures` script reads. A class that leaves one unbound is no
longer judged or measured by that norm. The norm is `partial`, and the `unbound-term` gap names it.

A norm that lists nothing is evaluated as before, so nothing is owed. To use it, add
`reads = "reads"` to `role.toml` and declare the property on the norm's class. Then write
`reads: [decision]` on the norm. An older CLI refuses a `role.toml` that has the key, so upgrade
every reader of the role first. [RFC-0079 §4](rfcs/0079-rules-read-another-corpus-through-a-role.md#4-translating-selects)
says what a list covers.
