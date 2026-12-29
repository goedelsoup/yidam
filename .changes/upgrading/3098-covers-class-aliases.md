### `covers` knows a class by the other names it declares

**Nothing to change (#3098).** It matters only if a class in your corpus has `aliases:`.

A class `organization` can declare `company` as another name. For that word, `yidam covers` said
`unmatched` and `yidam covers --across` said `matched`. Both now say `matched`, with the kind
`class`. The MCP `covers` tool gives the same answer, so its contract is now 0.70.0.

`yidam fit` lists the words that `covers` could not place. A word that a class declares with
`aliases:` leaves that list. A recorded call keeps the `unmatched` count it was written with.

The `aliases:` of a node are not read, as before.

**What to look for.** A question can now be covered where it was not.
