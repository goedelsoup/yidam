### due's asks clock names a tonpa.lock it could not read

**`yidam due` now says when its asks clock could not read `tonpa.lock` (#1665).**

The clock still answers, and `due` still exits zero.
Its line used to give a count as if the lock had been read.
With the lock unreadable, each pin is the declared `rev`, so an ask can read as moved.
The line now adds `could not read <file>` and says each pin is the declared `rev`.
With `[due] asks_after` set, a count that would read `ok` reads `unmeasurable` instead.
`yidam doctor` still fails its `corpora` check over the file and names the line.
A repository with no lock, or no open asks, sees no change.

A `tonpa.toml` that does not load is not covered here: it stops `due` (#2009).
