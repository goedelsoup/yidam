### `tonpa install` and `update` correct a locked node count

**`yidam tonpa install` and `tonpa update` now correct a `nodes` count in `tonpa.lock` that the graph does not read (#1960).**

Before, they wrote the count only when they unpacked or materialized a copy.
A copy that verified, or an update with nothing new, kept the lock's old number.
A lock written before #1945 counted class files too, so it held 5 where the graph read 3.
Now each command counts the installed copy and corrects the entry when the two differ.
Only `nodes` changes, and each command says so in one line per dependency corrected.
That line reads `upstream: tonpa.lock nodes 5 → 3`.
An entry with no count gets one, and its line reads `nodes (none) → 3`.
`install` then prints `tonpa.lock updated.`, as it does whenever it writes the lock.
A lock whose counts are already right is not rewritten.
`tonpa verify`, `status` and `list` still only read the number.

**What changes for you: the first `install` or `update` on an older lock changes `tonpa.lock`.**
That is true in CI too: a job that checks for a clean tree fails until the lock is committed.
Run `yidam tonpa install` locally and commit the corrected lock.
