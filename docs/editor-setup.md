# Editor setup

Three surfaces, and the split is deliberate.

| | |
|---|---|
| **`yidam serve --lsp`** | The language server. Diagnostics, definition, references, hover, rename, link completion, quick fixes — everything that is a *judgement*, computed by the same functions `yidam lint` runs. Any LSP-capable editor. |
| **The VS Code extension** | The views, claim decoration, the SCM commit box, task wiring — everything that is VS Code-shaped and has no LSP equivalent. |
| **`npx @goedelsoup/yidam-edit`** | A local web editor. The same verdicts in a browser, for a reader who has a corpus and a terminal and no configured editor. |

All three obey one rule, from [RFC-0016](rfcs/0016-editor-surface.md):

> **TypeScript computes affordances. The CLI computes verdicts.**

An **affordance** helps you navigate or write. For example, you can follow an edge or complete a commit message.
A **verdict** tells you whether the corpus passes a check.
The editor displays JSON verdicts from the CLI version your repository pins.
This keeps the checks consistent in the editor and the terminal.

**[Install the CLI](installation.md) first.** All three tools need an existing binary to display verdicts.

---

## Set up the language server

`serve --lsp` is in the **light default build** — the binary from any install channel already
has it. `--features vector-read` adds nothing to the LSP.

### What it serves

- **Diagnostics**, live. The checks read the working tree, which is right for a gate and wrong for
  an editor. The file you are typing into is the one whose findings you want. It is the one on
  disk that is stale. An overlay closes that. Every check reads through it without knowing it
  exists. The findings are about the buffer, and are still computed by the functions `yidam lint`
  runs.
- **Definition, references, hover** on `target:` scalars.
- **Rename** over [`yidam rename`](rfcs/0014-node-rename.md). F2 on a node, every inbound
  `target:` rewritten, the file moved, all in one `WorkspaceEdit` the *client* applies. That is
  what keeps undo working. The moved node gains a `moved-from:` line, so its ages carry. The ids in a
  question set follow. So do Markdown links, `cites:` and `references:`. A move between classes
  sets the node's `class:` and re-relativizes its own links. Refused outright, as an LSP error rather than an empty edit, if
  anything would dangle. The editor does not show what the rename left, so run `yidam lint` after it.
- **Completion** where a link is being written. A `relationship:` line offers relationships, and
  a `target:` line offers nodes. Declared edges rank first, as in the VS Code extension. The line
  is read from the buffer. The candidates come from the graph as of the last save.
- **Quick fixes** for the findings `yidam lint --fix` repairs, with the same edits. They are computed over
  the buffer, and your editor applies them. [The reference](cli-reference.md#checks-and-gates) lists
  the six checks and what is never repaired. A fix is offered on its diagnostic's line and on the line it
  edits. Fixing a finding the baseline accepts leaves a stale entry, and a stale entry fails the gate.
  The VS Code extension offers the same fixes from its last lint of the saved files. It offers none on a line
  that has changed since. The web editor does not show these.

### What a client gets for input it got wrong

One bad message costs that message and not the session.

| The client sends | The server does |
|---|---|
| A body that is not JSON | Answers `-32700` with a null id, and reads on |
| JSON that is not a request | Answers `-32600`, and reads on |
| A request for a method it does not have | Answers `-32601`. A notification is ignored |
| A request before `initialize` | Answers `-32002`. A notification is dropped |
| A second `initialize`, or any request after `shutdown` | Answers `-32600`. After `shutdown` a notification is dropped |
| A request method with no `id` | Ignores it, and does nothing |
| A notification with an `id` | Answers `-32601`, and does nothing |
| A request it fails on, which is a defect in `yidam` | Answers `-32603`, and reads on |
| A change it fails to judge, which is a defect too | Shows one error. The findings are out of date until a later change is judged |
| A `didOpen` or `didChange` with no whole text | Keeps the buffer as it was, and says so on stderr |
| `exit` with no `shutdown` first | Exits 1, before `initialize` too. After a `shutdown` it answered, it exits 0 |
| A header with no usable `Content-Length`, a body cut short, or one over 64 MiB | Says why on stderr and exits 2. The next message cannot be found |

Input that ends between two messages exits 0.

The server does not wait for `initialized`. `exit` ends the session at any time, with an `id` or
without one. A request whose `id` is `null` is still a request, and is answered under that `null`.

### Severity, and the rule that outranks it

Severity follows RFC-0016's table, and **baseline membership outranks severity in both
directions**. Inherited debt renders as a Hint however severe the finding is. `yidam lint` does
not ask *is the corpus clean?* — it asks *did this change make it less clean?*

The severity it reads is the **finding's**, which is not always its check's. A check is
declared at a level, and a finding can be raised past it. `missing-property` is declared
`warn`, and raises to `error` the omission of a property a class marked `required: true`. A
corpus-state finding that has outlived `escalate_after` escalates on age. The raised finding is
the one that fails CI, so it is the one that renders as an Error.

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

Set `root_dir` to the corpus root. The server uses the client’s `rootUri` to select the workspace.
Without it, the server runs `git rev-parse --show-toplevel` from its own working directory.
That directory may belong to another repository.

`markdown` is there because five of the six quick-fix checks read it: line citations, links and
catalog entries.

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

Keep `yaml-language-server` alongside `yidam`. The YAML server applies the JSON Schemas that `yidam schema` writes.
The yidam server checks the corpus. If your editor needs a `yaml.schemas` mapping, run `yidam schema --settings`.
Paste the mapping into your editor settings.

A repository may write its own schemas into `.yidam/schemas/`, stricter than the generic
ones. `yidam schema` marks every file it writes in its `$comment`. A target without the mark
refuses the run before anything is written. `yidam schema --force` replaces a file an earlier
release wrote unmarked.

## Install the VS Code extension

The extension adds five views, highlights claims and displays findings from `lint` and `graph-check` as diagnostics.
You can also run inherited mise tasks from the editor.

### Installing

**On VSCodium, Cursor, Windsurf, Antigravity IDE, Gitpod or code-server.** These read
[Open VSX](https://open-vsx.org/extension/goedelsoup/yidam-vscode). Search for *yidam* in the
extensions panel, or:

```sh
codium --install-extension goedelsoup.yidam-vscode
```

Google's documentation does not say which extension gallery Antigravity IDE reads. Users report
that it reads Open VSX; we have not tried it. If the search finds nothing, install the `.vsix` below.

**On VS Code itself**, download the `.vsix` from the
[latest `editor/v*` release](https://github.com/rigpai/yidam/releases) and install it by
hand:

```sh
code --install-extension yidam-vscode-<version>.vsix
```

VS Code searches the Microsoft Marketplace. The project publishes to Open VSX and GitHub Releases, so use the `.vsix` on VS Code.

### It activates only in a corpus

The extension activates when the workspace matches `workspaceContains:.yidam.toml` or `.yidam/**`.
The yidam template itself contains neither, so opening it leaves the extension inactive.

### How it finds a binary

In this order, and it never downloads or builds one:

1. The repository's own build (`.yidam/bin`)
2. `yidam.path`
3. `PATH`
4. The workspace's mise shims

The repository's own build outranks `PATH` deliberately. `mise run yidam-build` installs to
`.yidam/bin/`, beside the pin it was built from. A location like `~/.cargo/bin/yidam` is one
per *machine*, while the pin is one per *repository*. On a machine with two yidam repositories,
it is whichever built last. Preferring `PATH` would let one repository's pinned binary answer
for another's corpus. An explicit `yidam.path` still wins — that is somebody's decision, and
the rest is a default.

If the extension cannot read the CLI’s report format, it disables verdict features.
The status bar shows the mismatch. Run `yidam: Show binary and contract status` to identify the binary that answered.

### What a node rests on

In the **Corpus** view, expand a node to see the sources it cites.
Select a source to open its catalog entry. Only nodes with citations have children.

For each catalog entry, `yidam catalog audit` lists citing nodes in `cited_by`.
It resolves citations the same way as the `catalog-uncited` check.
The editor groups those citations by node so you can find its sources.
The report retains `used_by` for compatibility.

A source marked `not obtained` has yet to be retrieved.
Check lint diagnostics or the **Health** view for related findings.

The **Setup** row in **Health** shows what `yidam doctor` found.
It checks the binary, template provenance and age of the prelude.
Only `fail` appears in red. A missing vector index warning is normal for a light `reports` installation.
Hover over a finding to see how to fix it.

### Narrowing a view

Type in a focused VS Code tree to search visible labels.
To search by node path, class or open question, select the funnel in **Corpus** or **Open questions**.
You can also run `yidam: Filter the Corpus and Open questions views`.

The filter uses the `corpus-index` and `open-questions` reports.

- Enter text to match a label or node path.
- Use `class:<name>` to narrow the results by class.
- Use `is:open` to show nodes with an open question.
- Clear the search box to remove the filter.

A message indicates when the filter is active. A class count such as `3 of 12` means three nodes match.
View badges still show totals for the whole repository.
The filter clears when you close the window. It leaves **Phases**, **Health** and **Sangha** unchanged.

### Settings

Five of them, with defaults, in
[Configuration](configuration.md#editor-settings).

## Build the extension from a checkout

```sh
mise run ext-package -- dist/yidam-vscode.vsix   # packages, and checks what is in the package
code --install-extension yidam/editors/vscode/dist/yidam-vscode.vsix
```

To test extension changes, run `mise run ext-dev`.
It opens an Extension Development Host with a staged fixture.
See [how to work on the extension](contributing.md#the-editor-extension).

## Run the web editor

```sh
npx @goedelsoup/yidam-edit
```

No install, no configured editor, no extension host. It serves the corpus in the current
directory on `http://127.0.0.1:8788` and opens a browser at it.

```sh
npx @goedelsoup/yidam-edit --root /srv/corpus --port 9000 --no-open
```

`--root` names a corpus instead of inheriting the working directory. `--port` moves it.
`--no-open` starts the server and prints the URL rather than launching anything.

It renders status, a browsable graph, and one node at a time against its class declaration.
The `lint` and `graph-check` reports are there, and so are open questions.

Two pages go further. `/draft` lints a node as you type it, over `serve --lsp`, and never saves
it. `/act` is `propose` behind a button.

### It binds loopback, and there is no flag that changes that

The server authenticates nobody, so `--bind` does not exist. The flag that would deploy it is
the flag that makes it a service with no access control. A
container reaches it by publishing a port, which is the container's decision to make.

### What it computes

Nothing. Every finding on every page came off the same JSON envelope the extension reads. It
comes from the binary this repository pins — [RFC-0016](rfcs/0016-editor-surface.md)'s rule,
unchanged.
It resolves that binary the way the extension does, and says so in the header.

[RFC-0030](rfcs/0030-standalone-editor.md) specifies it. It is versioned on its own `edit/v*`
tag and published to npm; see [Versioning](versioning.md).
