### `serve --http` answers when its stderr is open and nobody reads it

**A full stderr no longer stops `yidam serve --http` (#2797).** A pipe that nobody reads fills up.
The server then waited to write its next line, and answered no request, `/healthz` included. A
client could fill the pipe with no token, by sending something that is not HTTP.

A thread of its own now writes stderr, so no request waits for it.

| What you may see | Why |
|---|---|
| `yidam: 4661 line(s) were dropped here, because stderr was not being read` | The server holds 64 KiB of lines for a slow reader, and drops what does not fit |
| An exit with an error takes up to 2 seconds longer | The server waits for its last lines to be read |
| A start takes up to 2 seconds longer | The same wait, before the first client, on a pipe that is already full |

With stderr read as it is written, no line is dropped and neither wait is noticeable. The lines and
their order are the same. `yidam serve --mcp` over stdio and `yidam serve --lsp` have not changed.

**What to do.** Nothing, if something reads the server's stderr. If you see the dropped line, read
stderr all the time or send it to a file.
