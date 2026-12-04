### A declaration carries its review, read from git history

**MCP contract 0.45.0 adds an optional `review` to each `licensed_edges` edge (Refs #1914).**

The `yidam graph` JSON report adds the same optional `review` to classes, properties and edges.
It holds a `state` of `drafted`, `attested` or `unattested`, and the `commit` that wrote the declaration.
Nothing is stored in a class file. The field is derived from git history and omitted where history cannot say.

**What changes for you: nothing to do.**
A consumer that validates with `additionalProperties: false` against an old schema copy must take the new one.
`attested` depends on the reading clone's signing configuration, and it gates nothing.
