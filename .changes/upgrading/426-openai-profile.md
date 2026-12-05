### `serve --mcp --profile openai` serves `search` and `fetch`

**`--profile openai` serves two tools for ChatGPT deep research (#426).**
`search` renders `retrieve`, and `fetch` renders `get_node`.
Every canonical tool refuses under it, with `not-in-profile`.
It needs a base for each `url`: `--public-base <url>`, or a top-level `public_base` in `.yidam/config.toml`.
See [the profile](mcp-server.md#as-two-tools-for-chatgpt-deep-research).

**What changes for you: nothing, unless you pass `--profile`.**
The MCP contract is 0.47.0. The handshake gains `profile`, null on a canonical server.
A corpus with `[serve] act = true` refuses the profile at startup.
