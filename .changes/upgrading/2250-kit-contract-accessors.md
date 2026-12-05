### The calculator kit reads the whole step contract

**`yidam_kit` gains `in_dir`, `out_dir`, `computed_dir`, `step` and `input_commit`, in Python and Rust (#2250).**
A calculator no longer builds `$YIDAM_OUT/.yidam/computed` by hand.
`computed_dir()` returns that directory, made if it is not there.

**What changes for you: `table()` now refuses a missing `$YIDAM_IN`.**
Before this release it read the table from the working directory instead.
Under `yidam run` the variable is always set, so a step sees no change.
Outside a run, set `$YIDAM_IN`, or pass `root` to the Python `table()`.
