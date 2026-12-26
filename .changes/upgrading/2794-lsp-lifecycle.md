### `yidam serve --lsp` holds a client to the order of a session

**This affects a script or an editor that speaks LSP to `yidam serve --lsp` (#2794).**

| The client sends | Before | Now |
|---|---|---|
| A request before `initialize` | It was answered | It is refused with `-32002` |
| A notification before `initialize` | It was acted on | It is dropped, except `exit` |
| A second `initialize` | It was answered, and the session started over | It is refused with `-32600` |
| A request after `shutdown` | It was answered | It is refused with `-32600` |
| A notification after `shutdown` | It was acted on | It is dropped, except `exit` |
| A request method with no `id` | It was answered with a null id | It is ignored, and nothing is done |
| `textDocument/didOpen` or another notification with an `id` | It was acted on, and not answered | It is refused with `-32601` |

The same rules hold for `$/yidam/barrier`. A `shutdown` that was refused, or that had no `id`, does
not count. `exit` after one exits 1.

**What to do.** Nothing for the VS Code extension or the web editor. An editor that follows the LSP
specification already sends messages in this order. A script must send `initialize` first, wait for
its answer, and give every request an `id`.
