# Editor surfaces

Three of them, and the split is deliberate.

| | |
|---|---|
| **`yidam serve --lsp`** | The language server. Diagnostics, definition, references, hover, rename, link completion, and quick fixes — everything that is a *judgement*, computed by the same functions `yidam lint` runs. Any LSP-capable editor. |
| [**`vscode/`**](vscode/) | The VS Code extension. The views, the claim decoration, the SCM commit box, the task wiring, the guards — everything that is VS Code-shaped and has no LSP equivalent. |
| [**`web/`**](web/) | `@goedelsoup/yidam-edit` — an Astro application served over loopback by `npx`. The one surface that needs no configured editor to reach, for a reader who has a corpus and a terminal. |

The rule all three obey is RFC-0016's:

> **TypeScript computes affordances. The CLI computes verdicts.**

## `yidam serve --lsp`

In the **light default feature set** — as, now, is `serve --mcp`. Both transports ship in
the binary everyone installs; `--features vector-read` makes MCP's `retrieve` fuse vector and
keyword rankings and adds nothing else.

```
cargo install --path yidam/cli                          # both transports
cargo install --path yidam/cli --features vector-read   # + semantic `retrieve`
```

### What it serves

- **Diagnostics**, live. The checks read the working tree, which is right for a gate and
  wrong for an editor: the file you are typing into is the one whose findings you want, and
  it is the one on disk that is stale. An overlay closes that — every check reads through it
  without knowing it exists, so the findings are about the buffer and are still computed by
  the functions `yidam lint` runs.
- **Definition, references, hover** on `target:` scalars.
- **Rename** — `textDocument/rename` over [`yidam rename`](../../docs/rfcs/0014-node-rename.md).
  F2 on a node, every reference to it that the command rewrites, the file moved, all in one
  `WorkspaceEdit` the *client* applies — which is what keeps undo working. Refused outright,
  as an LSP error rather than an empty edit, if anything would dangle.
- **Completion** where a link is being written: relationships on a `relationship:` line,
  nodes on a `target:` line. Declared edges rank first. The line is read from the buffer; the
  candidates come from the graph `yidam graph --format json` reports, as of the last save.
- **Quick fixes** — `textDocument/codeAction` offers the edits `yidam lint --fix` makes, computed
  over the buffer and applied by the *client*. A finding `--fix` would not repair is offered
  nothing. The answer comes from the last lint, so moving the cursor does not run another.

A message it cannot use costs that message and not the session.
[Editor setup](../../docs/editor-setup.md#what-a-client-gets-for-input-it-got-wrong) lists what a
client gets for each.

Severity follows RFC-0016's table, and **baseline membership outranks check severity in both
directions**: inherited debt is a Hint however severe the check is, because `yidam lint` does
not ask *is the corpus clean?* — it asks *did this change make it less clean?*

The extension carries that table a second time, in TypeScript, so that it can render a
diagnostic without a subprocess per keystroke. Both copies read
`yidam/sdks/parity/fixtures/diagnostic_severity/` rather than restating the table, which is
what keeps the editor's verdict and the gate's from drifting apart while each stays
internally consistent.

Completion is the same arrangement. The extension ranks the list in `vscode/src/graph.ts`, the
server in `lsp.rs`, and both read `yidam/sdks/parity/fixtures/link_completion/`. So Neovim and
Helix get the list VS Code shows.

### Neovim

```lua
vim.api.nvim_create_autocmd('FileType', {
  pattern = { 'yaml', 'markdown' },
  callback = function(args)
    local root = vim.fs.root(args.buf, { '.yidam' })
    if not root then return end
    vim.lsp.start({ name = 'yidam', cmd = { 'yidam', 'serve', '--lsp' }, root_dir = root })
  end,
})
```

`root_dir` matters: the server takes the workspace from `rootUri` when the client sends one,
and falls back to `git rev-parse --show-toplevel` from its own cwd. `markdown` is in the pattern
because five of the six quick-fix checks read it: line citations, prose links and catalog entries.

### Helix

```toml
# languages.toml
[language-server.yidam]
command = "yidam"
args = ["serve", "--lsp"]

[[language]]
name = "yaml"
language-servers = ["yaml-language-server", "yidam"]

[[language]]
name = "markdown"
language-servers = ["marksman", "yidam"]
```

Beside `yaml-language-server` rather than instead of it: that one applies the JSON Schemas
`yidam schema` writes, and the two answer different questions.

### VS Code

The extension does not use the LSP today. Its providers already cover navigation, and
migrating working code to gain a process would be a change with no user-visible upside. It
lacks rename — see [`vscode/README.md`](vscode/README.md). Its diagnostics come from
`yidam lint --format json`, and so do its quick fixes, which are the edits in the report's `fix` field.
That report is about the file on disk, so a line with unsaved changes is offered none.

### The web editor

`web/` is the one client that *does*, and for a reason neither of the others has: `/draft`
lints a node that is not on disk yet, and a buffer is reachable through nothing but an LSP
overlay. It spawns `yidam serve --lsp` as a child, supervised — one per process, started by the
first page to subscribe and stopped by the last to leave. See
[`web/README.md`](web/README.md).

It is published to npm on its own `edit/v*` tag — Layer 4's third artifact, versioned
independently of both the CLI and the extension. [`VERSIONING.md`](../../VERSIONING.md) has the
row; [`scripts/check-package.mjs`](web/scripts/check-package.mjs) is the gate that runs the
tarball before it can be published.
