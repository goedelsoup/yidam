### `yidam serve --http` on loopback announces itself, and `serve --list` finds it

**This affects anyone who starts the HTTP server on loopback (RFC-0104).** The server now writes
one small file outside the checkout once its corpus has loaded. It removes the file when it is
told to stop. A server on any other bind writes nothing.

The file names the endpoint, the corpus root, the domain, the pid, the version and the contract.
It says whether a token is required, and never holds the token. It sits in a directory only you
can read. `/healthz` gains a `Yidam-Instance` response header on a server that announces. Its body
and status are unchanged, and so is the MCP contract.

`yidam serve --list` prints the servers that are up, and `--format json` is for a program. It
asks each one whether it is still there. A killed server is reported as `stale`, and its file is
removed.

**What to do.** Nothing, unless you do not want the file. Pass `--no-announce` for one server.
Set `[serve] announce = false` for a corpus, or `YIDAM_SERVE_ANNOUNCE=0` for every server you
start. The flags, the key and the variables are `experimental`.
[Finding a running server](mcp-server.md#finding-a-running-server) has the rest.
