### `yidam serve --lsp` offers quick fixes

**The language server now answers `textDocument/codeAction` (#2539).** It offers the edits
`yidam lint --fix` makes, one finding at a time. Your editor applies them, and the server writes no file.

Five of the six checks it covers read Markdown. If your Neovim or Helix configuration starts yidam only for
YAML, add Markdown to it. [Editor setup](editor-setup.md#neovim) has the new configuration.

If you fix a finding your baseline lists, the gate fails until you remove that entry.

The VS Code extension and the web editor do not show quick fixes yet.

**A line citation is now checked against the unsaved text of the file it cites.** Before, a link
with `../` in it was checked against the saved file.
