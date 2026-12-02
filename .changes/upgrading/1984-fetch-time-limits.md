### A bundle fetch that gets no answer now fails

**`tonpa add`, `install` and `update`, and the bundle fetch in `cluster ask`, now fail instead of waiting without limit (#1984).**

Before, a server that accepted the connection and never answered held the command forever.
It printed nothing after `fetching …`.
Now a fetch fails when nothing arrives for 30 seconds.
That covers connecting, waiting for the answer, and any gap inside the body.
A fetch also fails when the whole bundle has not arrived after 300 seconds.
The error names the address and says it timed out.
It says which limit fired and how long it was.
It names the variable that raises it.
`YIDAM_FETCH_IDLE_SECS` sets the first limit and `YIDAM_FETCH_TOTAL_SECS` the second.
Each holds whole seconds.
A value that is not a positive whole number is refused before any request is sent.
A refused connection still fails at once.

**What changes for you: a bundle that takes more than 300 seconds to arrive now fails unless `YIDAM_FETCH_TOTAL_SECS` is raised.**
Set it where the fetch runs, in CI or on a slow link.
