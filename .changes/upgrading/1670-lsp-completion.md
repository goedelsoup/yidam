### `yidam serve --lsp` completes link relationships and targets

**The language server now answers `textDocument/completion` where a link is being written (#1670).**

A `relationship:` line offers the class's declared relationships first, then the ones in use.
A `target:` line offers nodes, as paths from the node being edited.
This is the list the VS Code extension already shows, ranked the same way.
Neovim, Helix and any other LSP client now get it with no configuration change.
The line is read from the buffer, and the candidates come from the graph as of the last save.
The VS Code extension is unchanged and still computes its own list.
