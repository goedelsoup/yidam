### `lint` fails on a benchmark goal whose node is gone

**`goal-node-missing` is now an error (#3193).** It was a warning in 0.38, and that release's note
announced this. A repository without `.yidam/bench/goals.yml` sees no change.

**What fails.** `yidam lint` exits 1 where a goal's `expect` names a node that does not exist. It also
exits 1 where `goals.yml` cannot be read, because then no goal was checked.

**What to do.** Run `yidam lint`. For each finding, correct the id or remove the goal. Correct a file
that cannot be read. `yidam lint --bless` records the findings you mean to keep.
