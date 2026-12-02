### `retrieve` is no longer described as semantic search

**The `retrieve` tool's description now opens "Search over corpus nodes." instead of "Semantic search over corpus nodes." (#1853).**

The MCP contract moves from 0.41.0 to 0.41.1.
With a local index the tool returns a ranking fused from the vector and keyword rankings.
The old opening named only the vector half.
The rest of the description is unchanged, and so are the tool's arguments and answers.

**What changes for you: nothing, unless a client matches the old description text.**
Such a client should read the new text from `tools.json`.
