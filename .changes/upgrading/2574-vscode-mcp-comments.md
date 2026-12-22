### `yidam migrate scaffold` reads comments in `.vscode/mcp.json`

**`--entry vscode-mcp` accepts comments and trailing commas (#2574).** VS Code allows both. A file
that registers `yidam` now counts as in place. It was refused before, which stopped the migration.

A file that cannot be read is refused with the parse error. The file is never edited.
