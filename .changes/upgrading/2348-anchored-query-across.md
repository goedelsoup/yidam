### An anchored `yidam query --across` answers

`yidam query 'concept~"…"' --across`, and the MCP `query` tool with `across: true`, was refused `anchor-across`.
It now enters each corpus through that corpus's own nodes, and each corpus's walk starts from its own entries.
`--anchor-k` counts per corpus, so a spanning anchor can open on more entries than `k`.

The `anchor` report carries `k_per: "corpus"`, on every anchor.
Each entry carries `origin`: null for this repository, the package name for a dependency.
A dependency's entry is qualified `pkg::class/name.yml`.
Without an index, every corpus is entered by keyword, and `degraded` says so once.

`anchor-across` remains for an index that holds no rows for a dependency the anchor could enter.
That is a remote index (`[index.remote]`), or a local index built before the dependency was installed or with `merge_imported_index` off.
For the local case, run `yidam embed && yidam index build`.

A client that read `anchor.entries` as one corpus's entries should read each entry's `origin`.
The MCP contract is 0.59.0.
