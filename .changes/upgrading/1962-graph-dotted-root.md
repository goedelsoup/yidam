### `graph` and `neighbors` find a node's links under a dotted root

**`yidam graph` and `yidam neighbors` now resolve a link when the root is written with a `.` or a `..` (#1962).**

Only a root spelled with a `.` or a `..` is affected.
That is `--root .`, `--root ./repo`, `--root ../repo` or `YIDAM_ROOT=.`.
Before, `graph` printed each link as written and its JSON carried an empty `resolved`.
`neighbors` reported no neighbours, and both exited 0.
Now each link resolves as it does under `--root repo` or an absolute root.
A link is inside the corpus by the rule the model, `pack` and the exports use.
That rule strips the corpus directory with its `.` and `..` resolved.

One gap comes with that rule.
A root that climbs, such as `../repo`, reads as `repo`.
So a link that climbs past the root's parent into another directory named `repo` reads as inside.
