### `serve --mcp --tools` serves a subset of the canonical tools

`serve --mcp --tools retrieve,get_node,open_questions` serves only the named tools.
A corpus can set the same list as `[serve] tools` in `.yidam/config.toml`, and the flag overrides it.
The plugin's launcher passes `YIDAM_SERVE_TOOLS` as `--tools`.
Every other canonical tool refuses with `not-in-profile`.

The handshake gains `capabilities.yidam.tools`, null when every tool is served.
Its `instructions` end with a sentence naming the tools, when there is a list.
The MCP contract is 0.57.0.

Nothing changes for a server started without the flag or the key.
