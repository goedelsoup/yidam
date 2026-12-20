### Every MCP tool lists `annotations`

`tools/list` now carries MCP's four behaviour hints on every tool.
A client reads `readOnlyHint` to decide whether a call needs a person's approval.
Before, no tool carried them, so a client treated every `retrieve` as a possible write.

`readOnlyHint` is false on `propose` and `doubt`, and true on the other 18 tools.
Neither write is destructive, and both are idempotent.
`openWorldHint` is true on `search_sources` and `resolve_source` only.
Under `--profile openai`, `search` and `fetch` carry the hints of `retrieve` and `get_node`.

The MCP contract is 0.53.0.
