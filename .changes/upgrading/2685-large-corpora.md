### Large corpora answer faster

A one-hop `yidam query` over 64,000 generated nodes takes 3 seconds, where it took 36 minutes.
`yidam lint` takes about a third of the time it did at that size. Catalog entries, and the edges
a class declares, now add little to it. `yidam neighbors`, `yidam retrieve --where` and the MCP
server find a node by its id instead of scanning for it. No answer changed.

`yidam show class/name` now reads two files: the node's and its class's. It does not load the
corpus. **It therefore prints the node, and exits 0, where a fault elsewhere used to stop it:**

- `[serve] act = true` in a checkout with no git committer identity.
- `[index.remote]` with no credentials, in a shallow clone, or with a bad name under `corpora`.
- A local vector index that cannot be read.
- A source packs directory that cannot be read.
- A projection whose declared id is missing or malformed.
- Another class, node, skill or decision file that cannot be read.
- A `tonpa.toml` or `tonpa.lock` that does not parse.

It no longer prints the warnings that loading prints, about the genesis commit and about
`embed.config.json`. It still stops where `config.toml` does not parse, and where the node's
own file or its class's cannot be read.

Any other spelling loads the corpus as before, and so does a dependency's node. So does a
corpus with `[serve] record = true`.

A script that ran `yidam show` to test that a corpus loads should run `yidam claims` instead,
which still loads it. Otherwise there is nothing to do.
