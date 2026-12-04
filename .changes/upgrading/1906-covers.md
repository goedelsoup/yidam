### `covers` says which words of a question the corpus names

**A new core MCP tool, `covers`, says which words of a question the corpus has no name for (#1906).**

**Its twin is the new command `yidam covers "<question>"`.**

The MCP contract moves from 0.43.0 to 0.44.0.
The tool reads names only: classes, properties, relationships, node labels and slugs.
It reads no description, makes no model call and makes no retrieval call.
A pass is advisory and does not mean the question is answerable.

**The call record gains an `unmatched` key on every line.**
It counts the words of a `covers` question that matched no name, and is null for every other tool.
It never holds the words.

**What changes for you: nothing, unless a reader of the call record rejects an unknown key.**
Such a reader must now accept `unmatched`.
A client that never calls `covers` sees one more tool in the listing.
