### `neighbors` refuses an id that names no node

**`yidam neighbors` now exits 1 when its id names no node, as `query --paths` does (#1956).**

Before, it printed `Node not found.` and exited 0.
Now it prints a `rejected (unknown-node)` line naming the id, and exits 1.
The JSON report keeps its shape, with an empty `node`, and also exits 1.

Four readers of a typed node id now share one rule.
They are `neighbors`, `query --paths`, a `bench` goal's `expect` and a citation's `node:`.
Each accepts `a/x`, `a/x.yml`, a leading `./` or `/`, and a leading `.yidam/corpus/`.
So `neighbors ./a/x` now finds `a/x`, where it was refused before.
Only one trailing `.yml` comes off now.
So `a/x.yml.yml` names a node called `a/x.yml.yml`, not `a/x`.

**What changes for you: a script that runs `neighbors` on an unknown id now sees a failure.**
Check the exit code, or test the id with `yidam query` first.
An id written with two `.yml` endings now needs one.
