### `serve --http` answers when nobody is reading its stderr

**A write to stderr that fails no longer costs a client its answer (#2779).** `yidam serve --http`
used to stop what it was doing when a diagnostic could not be written. A supervisor that closes the
pipe it started the server on brings that about.

| What was being written | Before | Now |
|---|---|---|
| Why an access token was refused, under `--oauth` | The connection closed | `401`, with `WWW-Authenticate` |
| A warning about the corpus, reloaded after a write | JSON-RPC error `-32603`, though the write was made | The tool's result |
| The banner, at startup | The server exited 101 | The server starts |

The lines that could not be written are lost. `yidam serve --mcp` over stdio still exits when its
stderr is closed before it starts (#2796).

**What to do.** Nothing.
