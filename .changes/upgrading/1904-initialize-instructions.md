### `initialize` now returns `instructions`

**The MCP handshake carries an `instructions` string saying which tool to start from and how the rest sequence (#1904).**

The MCP contract moves from 0.41.1 to 0.42.0.
The string is `tools.json`'s own top-level `instructions`, the same for every corpus and tier.
It names `retrieve` as the place to start and `estimate` as the call before `query` or `pack`.
It says an empty answer carries an `absence` code, and that `propose` is the one tool that writes.
It points at `capabilities.yidam` for what this server backs and does not restate it.

**What changes for you: nothing, unless a client shows `instructions` to its model.**
Such a client now sends about two hundred more words at connect time.
A client that ignores the field is unaffected, and no tool, argument or answer moves.
