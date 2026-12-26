### One bad message no longer ends a `yidam serve --lsp` session

**This affects an editor or a script that speaks LSP to `yidam serve --lsp` (#2781).**

| The client sends | Before | Now |
|---|---|---|
| A body that is not JSON | The server stopped, exited 0 and said nothing | It answers `-32700` and reads on |
| JSON that is not a request | It said nothing, or answered `null` | It answers `-32600` and reads on |
| A message over 64 MiB | It was read, or the process aborted where the memory was not there | It says so on stderr and exits 2 |
| A `didChange` with no whole text | The buffer became empty, and its findings were wrong | The buffer stays as it was |
| `exit` with no `shutdown` first | It exited 0 | It exits 1, as the LSP specification asks |
| A request for a method it does not have | It answered `null` | It answers `-32601` |
| A body cut short, or a header with no `Content-Length` | It exited 0 and said nothing | It says why on stderr and exits 2 |

A request that panics is now answered `-32603`, and the session goes on. It used to end the process.
A change that panics shows one error in the editor. Its findings are out of date until a later
change is judged.

**What to do.** Nothing for Neovim, Helix, the VS Code extension or the web editor. A file over
64 MiB can no longer be edited through this server. A script that
checks the exit code must send `shutdown` before `exit`.
