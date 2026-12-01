### `tonpa` counts a dependency's nodes as the graph reads them

**`yidam tonpa add`, `install` and `update` now lock the number of nodes the graph reads from a dependency (#1945).**

Before, the count was every file under the dependency's `corpus/`, so each class file counted as a node.
A dependency with 3 nodes in 2 classes was locked, listed and reported as 5.
Fetched and pinned dependencies are both counted this way now.
The `add` line and `tonpa list` show the new number, as does `tonpa status` for a fetched dependency.

**What changes for you: nothing needs doing.**
Nothing but `tonpa list` and `tonpa status` reads the number, and `tonpa verify` does not check it.
A committed `tonpa.lock` keeps its old number until the dependency is next written.
`tonpa install` writes it when the unpacked copy is missing, as in a fresh clone.
`tonpa update` writes it when the dependency has moved.
An installed copy that verifies, or an update with nothing new, leaves the old number.
To correct it now, delete `.yidam/tonpa/<name>/` and run `yidam tonpa install`.
