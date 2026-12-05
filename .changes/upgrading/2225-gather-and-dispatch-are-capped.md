### `gather` and `dispatch` are held to `max_open_proposals`

**`yidam gather` and `yidam dispatch` now read `[cluster] max_open_proposals` (#2225).**
Their `propose/*` branches always counted against the cap, but neither command checked it.
A gather could push the count over the cap, and the next `propose` was refused.

**What changes for you: nothing, unless your corpus sets the cap.**
At the cap, neither command opens a new branch. Re-landing onto a branch that stands is allowed.
`dispatch` refuses the seat before its elector runs. See [configuration.md](configuration.md).
