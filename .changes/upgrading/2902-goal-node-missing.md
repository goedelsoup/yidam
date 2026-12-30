### `lint` warns on a goal whose node is gone, and a later release makes it an error

**A new check, `goal-node-missing`, reads `.yidam/bench/goals.yml` (#2902).** It is a warning in
0.38 and an error from 0.39. A repository without that file gets no new finding.

**What it reports.** A goal's `expect` can name a node that was deleted, or renamed by hand. No arm of
`yidam bench` can return that node. The finding gives the goal, the node and the line.

**What to do before 0.39.** Run `yidam lint`. For each finding, correct the id or remove the goal.
In 0.39 an uncorrected one fails the gate. `yidam lint --bless` in 0.39 records those you mean to keep.

- `yidam rename` and `yidam migrate` already edit the goals they affect, so neither causes a finding.
- A goal may name a node of a dependency. It is reported only where the installed copy has no such node.
- A `goals.yml` that `yidam bench` refuses to read is reported by the same check.
