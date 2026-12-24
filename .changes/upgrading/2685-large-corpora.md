### Large corpora answer faster

A one-hop `yidam query` over 64,000 generated nodes takes 3 seconds, where it took 36 minutes.
`yidam lint` takes about a third of the time it did at that size. Catalog entries, and the edges
a class declares, now add little to it. `yidam neighbors`
and the MCP server's `get_node`, `claims`, `neighbors` and `retrieve` look a node up by its id
instead of scanning for it. No answer changed.

`yidam show class/name` now reads that node's file and its class file, and does not load the
corpus. A corpus whose dependencies do not load can still show its own nodes. An id in another
spelling, a dependency's node, or a corpus with `[serve] record = true` loads as before.

There is nothing to do.
