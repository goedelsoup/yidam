### `yidam intersect diff` reads a binding at two commits

**`intersect diff <name> <base>..<head>` says which bound nodes a change touched (#2339).**
It reads both commits from their trees and checks neither out.
It lists each seat, and whether it moved between the two commits.
Each layer lists its bound nodes as `entered`, `left`, `moved` and `carried`.
A node renamed with `yidam rename` is one node, through its `moved-from:` line.
A `moved-from:` that pairs nothing is listed under `unresolved_moves`, with the reason.
It refuses a live path seat, and a dependency seat whose pin moved between the commits.
It evaluates no norm yet. See [RFC-0085](rfcs/0085-a-change-is-read-at-two-revisions.md).
Nothing is owed on upgrade.
