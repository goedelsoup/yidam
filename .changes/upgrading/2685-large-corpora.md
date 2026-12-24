### Large corpora answer faster

A one-hop `yidam query` over 64,000 generated nodes takes 3 seconds, where it took 36 minutes.
`yidam lint` takes about a third of the time it did at that size. Catalog entries, and the edges
a class declares, now add little to it. `yidam neighbors` and the MCP server find a node by its
id instead of scanning for it. No answer changed.

`yidam show class/name` now reads two files: the node's and its class's. It does not load the
corpus, so a broken dependency no longer stops it. Any other spelling loads the corpus as
before, and so does a dependency's node. So does a corpus with `[serve] record = true`.

There is nothing to do.
