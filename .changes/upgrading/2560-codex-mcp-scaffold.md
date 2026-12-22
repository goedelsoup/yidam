### `yidam migrate scaffold` can register the MCP server for Codex

**`--entry codex-mcp` writes `.codex/config.toml` (#2560).** Codex then starts the server from your
`.yidam/bin/` pin. See [Codex](mcp-server.md#codex).

Nothing changes unless you ask for it. To add it:

```bash
yidam migrate scaffold --entry codex-mcp
```

A `.codex/config.toml` of your own is not edited; the command prints the table to add. Trust the
project in Codex before you expect the server.

If you copied the old snippet with `command = "yidam"`, it skips the pin. `yidam doctor` now warns
about it. The server's startup banner also names the binary it runs.
