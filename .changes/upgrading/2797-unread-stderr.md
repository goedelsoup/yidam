### `serve --http` answers when its stderr is open and nobody reads it

**A full stderr no longer stops `yidam serve --http` (#2797).** A pipe that nobody reads fills up.
The server then waited to write its next line, and answered no request, `/healthz` included. A
client could fill the pipe with no token, by sending something that is not HTTP.

A thread of its own now writes stderr, so no request waits for it.

| What you may see | Why |
|---|---|
| `yidam: 4661 line(s) were dropped here, because stderr did not take them in time` | The server holds 64 KiB of lines for a slow reader, and drops what does not fit |
| A line that ends in `… (cut short: 70000 bytes in all)` | The server keeps the first 32 KiB of one line |
| ``oauth: refused a bearer token: `kid` "kkk"… (400000 bytes in all)`` | A refusal repeats 128 bytes of what a token says, and no more |
| An exit with an error takes up to 2 seconds longer | The server waits for its last lines to be read |
| A start takes up to 2 seconds longer | The same wait, before the first client, on a pipe that is already full |

With stderr read as it is written, neither wait is noticeable. The order of the lines is the same.
A burst of more than 64 KiB can still drop lines, even with stderr on a file. We know of no request
that causes one.

**A signal loses what is still queued.** On SIGTERM or SIGKILL the server ends without writing it.
Before, each line was written before the server moved on.

`yidam serve --mcp` over stdio and `yidam serve --lsp` have not changed.

**What to do.** Nothing, if something reads the server's stderr. If you see dropped lines, read
stderr all the time or send it to a file.
