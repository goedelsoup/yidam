### The yidam plugin installs into ChatGPT and Codex

**`yidam/plugin/` is now a Codex plugin too (#2559).** It carries the same skills and MCP
server, from a marketplace at the repository root. See [the plugin's README][codex-plugin].

Nothing changes unless you install it. It runs `YIDAM_BIN` or `yidam` on `PATH`, never a
binary from the folder you open, and wires no hook.

[codex-plugin]: https://github.com/goedelsoup/yidam/blob/main/yidam/plugin/README.md#chatgpt-and-codex
