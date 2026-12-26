### `serve --http` answers when nobody is reading its stderr

**A write to stderr that fails no longer costs a client its answer (#2779).** `yidam serve --http`
used to stop what it was doing when a diagnostic could not be written. A supervisor that closes the
pipe it started the server on brings that about.

| What was being written | Before | Now |
|---|---|---|
| Why an access token was refused, under `--oauth` | The connection closed | `401`, with `WWW-Authenticate` |
| A warning about the corpus, reloaded after a write | JSON-RPC error `-32603`, though the write was made | The tool's result |
| The banner, at startup | The server exited 101 | The server starts |

The lines that could not be written are lost.

**Two starts still fail with stderr closed (#2796).** `yidam serve --http` exits 101 where another
binary shadows the one the repository pins, because that warning comes before the server binds.
`yidam serve --mcp` over stdio exits 101 in every repository. An error at startup exits 101 there
too, and not 2. Over HTTP it exits 2.

**What to do.** Nothing.
