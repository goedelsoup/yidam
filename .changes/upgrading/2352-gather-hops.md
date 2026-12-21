### A gather may hop and count across peers

**A gather's query may now hop over a relationship, and count it with `#rel` or `#^rel`** (#2352).
A `[peers.<name>]` table may be written the way a binding's layer is.
A class may map to a list, and `properties` may be nested per pair of classes.
`relationships` binds a local relationship to the peer's, with `direction = "same"` or `"reversed"`.
See [`gather`](cli-reference.md#gather-cites-its-peers-and-merges-nothing).

**Every gather spec that ran before runs to the same report.** No file needs to change.

**A peer that does not bind a relationship the query names is `unaligned`.**
So is a peer where a class the query lands on has no `answer` or `key` bound.
A peer that cannot be asked every class combination is `unaligned` too, rather than asked a part.

**A cluster's ask record gains an `also` field for a peer asked several queries.**
It is written only for such a peer.
An asker from an older release drops it, and its record is refused rather than half-read.
