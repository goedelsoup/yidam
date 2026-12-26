# Editor setup

Three surfaces, and the split is deliberate.

| | |
|---|---|
| **`yidam serve --lsp`** | The language server. Diagnostics, definition, references, hover, rename, link completion, quick fixes — everything that is a *judgement*, computed by the same functions `yidam lint` runs. Any LSP-capable editor. |
| **The VS Code extension** | The views, claim decoration, the SCM commit box, task wiring — everything that is VS Code-shaped and has no LSP equivalent. |
| **`npx @goedelsoup/yidam-edit`** | A local web editor. The same verdicts in a browser, for a reader who has a corpus and a terminal and no configured editor. |

All three obey one rule, from [RFC-0016](rfcs/0016-editor-surface.md):

> **TypeScript computes affordances. The CLI computes verdicts.**

An affordance is a navigation or authoring convenience whose failure mode is *not helping* —
go-to-definition on an edge, completion in a commit message. A verdict is a statement about
whether the corpus is sound. Verdicts cross the process boundary as JSON from the binary the
repository pins, and the editor renders them. It never derives them, because a TypeScript
re-implementation of the checks is precisely the drift the RFC set exists to close.

**Install the CLI first.** No surface bundles, downloads, or builds a binary; with none
reachable there is nothing to render. See [Installation](installation.md).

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
  question set follow. A move between classes
  re-relativizes the node's own `target:` links. Refused outright, as an LSP error rather than an empty edit, if
  anything would dangle.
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

`root_dir` matters. The server takes the workspace from `rootUri` when the client sends one,
and otherwise falls back to `git rev-parse --show-toplevel` from its own cwd. That is not
necessarily the corpus you meant.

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

Beside `yaml-language-server` rather than instead of it: that one applies the JSON Schemas
`yidam schema` writes, and the two answer different questions. `yidam schema --settings` prints
the `yaml.schemas` mapping to paste into an editor that wants one.

A repository may write its own schemas into `.yidam/schemas/`, stricter than the generic
ones. `yidam schema` marks every file it writes in its `$comment`. A target without the mark
refuses the run before anything is written. `yidam schema --force` replaces a file an earlier
release wrote unmarked.

## Install the VS Code extension

Five views over the corpus, lint and `graph-check` verdicts as diagnostics, claim decoration,
and the inherited mise tasks as editor tasks.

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
[latest `editor/v*` release](https://github.com/goedelsoup/yidam/releases) and install it by
hand:

```sh
code --install-extension yidam-vscode-<version>.vsix
```

VS Code reads the Microsoft Marketplace and nothing else, and this project does not publish
there — the publisher needs an Azure DevOps organisation that does not exist yet. That is stated
rather than papered over: a documented install line that cannot succeed is exactly what
`install-channels.yml` was written to catch.

### It activates only in a corpus

`workspaceContains:.yidam.toml` or `.yidam/**`, and nowhere else. Opening a repository that is
not a derived corpus activates nothing, which is intended — including the yidam template
repository itself, which has neither.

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

If the binary it finds speaks a report contract this build does not understand, verdict
features are disabled and the status bar says so. The extension does not guess at an envelope
it cannot read. `yidam: Show binary and contract status` reports which binary answered.

### What a node rests on

A reader looking at a node in the Corpus view could not ask what it is sourced from without
leaving the view. Sources now hang under the node that cites them, and clicking one opens the
catalog entry. Only nodes that cite something get children.

The edge comes from the CLI: `catalog audit` gained `cited_by`, naming the corpus instances
that link to each entry — resolved by the same function `catalog-uncited` gates on. Its
`used-by` and `drift` fields are kept for compatibility, and `drift` is now always null. The editor inverts source → nodes into node → sources, which
is a re-index of what the report said rather than a second opinion about what a citation is.

An unretrieved source says `not obtained` and is not reddened, and drift is a tooltip: both
are already verdicts elsewhere, in the lint diagnostics and the Health view.

Health also opens with a **Setup** row from `yidam doctor` — the right binary, a recorded
provenance, a prelude that is not too stale. It is a precondition rather than a gate, so only
`fail` renders red; a light `reports` install with no vector index warns and is normal. Each
remedy is stated in a tooltip and never offered as a click.

### Narrowing a view

The views were built against a four-node fixture. A real derived corpus is 90 nodes across 13
classes. That is thirteen collapsed groups, and a long scroll inside whichever one you open.
The Open questions view is a flat list of sixty-four.

VS Code already narrows a tree — focus one and start typing. It matches the rendered label and
nothing else, so it cannot ask *which class is this in* or *which of these carry an open
claim*. `yidam: Filter the Corpus and Open questions views`, on the funnel in either view's
title bar, asks both by reading `corpus-index` and `open-questions` rather than the screen.
Free text matches a label or a node path, `class:<name>` restricts by class, and `is:open`
keeps the nodes the report names.

The filter lives in memory and is gone with the window — deliberately not a setting, because a
committed one would hide part of a corpus in a window whose reader did not narrow anything. A
narrowed view says so in its message and a narrowed class reads `3 of 12`; the badges keep
counting the repository rather than the view.

Phases, Health and Sangha are not filtered. Health is five rows by construction, Phases and
Sangha are bounded by how many branches a repository has, and nothing measured says they scroll.

### Settings

Five of them, with defaults, in
[Configuration](configuration.md#editor-settings).

## Build the extension from a checkout

```sh
mise run ext-package -- dist/yidam-vscode.vsix   # packages, and checks what is in the package
code --install-extension yidam/editors/vscode/dist/yidam-vscode.vsix
```

`mise run ext-dev` instead opens an Extension Development Host against a staged fixture, which
is the loop for working *on* it — see [Contributing](contributing.md#the-editor-extension).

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
