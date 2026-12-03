### `initialize` now returns `instructions`

**The MCP handshake carries an `instructions` string saying which tool to start from and how the rest sequence (#1904).**

The MCP contract moves from 0.41.1 to 0.42.0.
The string is `tools.json`'s own top-level `instructions`, the same for every corpus and tier.
It names `retrieve` as the place to start, `estimate` before `query` or `pack`, the `absence` code on an empty answer, and `propose` as the one tool that writes.
It points at `capabilities.yidam` for what this server backs and does not restate it.

**What changes for you: nothing, unless a client shows `instructions` to its model.**
Such a client now sends about two hundred words more at connect time.
A client that ignores the field is unaffected, and no tool, argument or answer moves.
