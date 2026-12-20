### Every MCP tool error begins with a code from the contract's `refusals` map

The contract has a new top-level `refusals` map, from each code to what it means.
Every tool error's text begins with one of its codes and a colon.

These refusals were free text and now carry a code:

- An unknown tool name begins `unknown-tool:`. It began `unknown tool:`.
- `neighbors` on a dependency's node begins `crosses-corpus:`.
- `licensed_edges` on a class it cannot find begins `unknown-class:`, and on one it cannot parse `class-unreadable:`.
- `search_sources` and `resolve_source` failures begin `source-failed:`.
- Under the OpenAI profile, `fetch` of an unknown notice begins `unknown-node:`.

A client matching on `unknown tool` must match `unknown-tool:`.
The MCP contract is 0.56.0.
