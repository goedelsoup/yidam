### `covers --across` says which corpus names each word, and the `elsewhere` hint reads names

**Nothing to change (#2800).** `yidam covers` and the MCP `covers` tool take a new argument, and a
call without it is answered exactly as before.

`covers --across` looks each word up in this corpus and in each installed dependency. Every
matched line names the corpora that matched it, with this corpus as `.`. A `spans` line lists the
fewest corpora that name every matched word. A live path dependency is read and marked
`(unpinned)`. With no dependency installed it answers for this corpus and says so.

The MCP tool takes `across: true` for the same answer. A row gains `corpora`, and the answer gains
`across.corpora` and `across.spans`. The MCP contract is now 0.68.0.

An empty `query` already listed the dependencies holding the class, as `absence.elsewhere`. It
looked for a directory of the class's name. It now asks each dependency whether it names the
class. A dependency may do so by slug, by label, or by a name declared with `aliases:`. So a dependency that files the
class under another name is listed, and the message gives that name.

**What to do.** Nothing. A client that read `absence.elsewhere` may now see a dependency it did
not see before. `--across` does not reach a class under another name, so query that dependency
for the name the message gives. [Asking whether the corpus has words for a
question](cli-reference.md#asking-whether-the-corpus-has-words-for-a-question) has the rest.
