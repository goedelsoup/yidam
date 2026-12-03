### An edge into an open question is no longer measured against it

**`edge-standing-unheld` now skips an endpoint whose `label` begins with `?` (#2051).**

A question's claim property says whether it is answered.
It does not say how well the corpus knows what bears on it.
So a `verified` edge from a measure into an open question is no longer reported.
The other end is still compared, as before.

**What changes for you: mark an open question's label with `?` to take its edges out of the check.**
Quote the label, as `.yidam/.vendor/prelude/GRAPH.md` says.
Take the `?` off when the question closes.

A corpus that writes no `?` sees no change.
The marker still gates nothing, and no check reports a missing one.
