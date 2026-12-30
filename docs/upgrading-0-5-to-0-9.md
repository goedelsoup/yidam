# Upgrade notes, 0.5 to 0.9

*The notes of the releases from `cli/v0.5` to `cli/v0.9`.*

[Upgrade notes](upgrading.md) holds the newest releases and lists every older page.

**A note's commands date from its release.** Read
[what to set first](upgrading.md) before you run one from this page.

## cli/v0.9.0

### `serve` refuses a directory that is not a corpus

Both `yidam serve --mcp` and `yidam serve --mcp --http` now check for a `.yidam/` directory at startup.

**Who this affects.** Check where your MCP client starts the server.
If that directory lacks `.yidam/`, the server now exits immediately.

Previously, the server started there and returned empty results.
The handshake reported `nodes: 0`, `skills: 0` and `decisions: 0`, just as it did for an empty corpus.
Only `domain` differed, and the server took that value from the directory name.
The warning went to stderr, so HTTP clients missed it.

**The repair.** Configure your client to start the server in the corpus root.
If the client starts elsewhere, change directories in the launch command.

```json
{
  "mcpServers": {
    "yidam": {
      "command": "sh",
      "args": ["-c", "cd /abs/path/to/my-corpus && exec yidam serve --mcp"]
    }
  }
}
```

The [Claude Code plugin](mcp-server.md#claude-code-as-a-plugin) does this for you and checks
before it spawns.

**Empty corpora still work.** The server can start as soon as the repository has a `.yidam/` directory.
You can connect before writing your first node.

See [#549](https://github.com/goedelsoup/yidam/issues/549).
