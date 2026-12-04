### Materialize refuses a damaged artifact

**`vault materialize` re-hashes each cached artifact and refuses one that no longer matches its digest (#2164).**

It places nothing for that artifact and removes the file an earlier run placed for it.
It names the cache's copy on stderr and exits non-zero with the remedy `vault verify` gives.
Delete that copy, then run `vault pull`: the cache counts a damaged copy as held.
Stdout still lists only the paths placed, and a run with nothing damaged prints what it did before.
