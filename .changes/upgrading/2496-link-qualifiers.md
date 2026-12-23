### A link may carry a qualifier its class declares

**An edge in a class file may hold `qualifiers:`, and `yidam query` filters a hop on one (#2496).**
Each entry is a `name` and a closed list of string `values`. A link then writes the key beside
`relationship`, such as `status: pending`. The query is `agency -permits[status=pending]-> site`.
[Class files](configuration.md) says how to declare one.
[Filtering a hop](cli-reference.md#filtering-a-hop) says how to ask.

**Two new checks are errors and gate.** They are `edge-qualifier-invalid` and `edge-qualifier-value`.
Neither can fire until a class writes `qualifiers:`. `edge-key-undeclared` is still a warning, and it
now skips a key that a class declares.

**Run `yidam schema` after declaring one.** Your editor underlines the new key until you do.

**An older `yidam` ignores the declaration.** Its `lint` warns `edge-key-undeclared` on each link that
carries the key, and does not gate. Its `query` refuses the filtered hop as `parse`. Move every
checkout and CI pin to this release before you rely on the two checks.

The SDKs, the exports and the MCP tools do not carry link qualifiers yet. Do nothing unless you want
to declare one.
