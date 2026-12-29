### `migrate class` renames an edge that the class declares at itself

**Nothing to change (#3050).** It matters only if a class declares an edge whose `target:` is itself.

`yidam migrate class` left that edge naming the old class. Every instance linked by it then
failed `edge-target-class`. The `reach` and `concept` classes of the `streamflow` example each
declare one.

The edge is now renamed with its class, and so is its mirror.

An edge written as a flow mapping on one line is renamed too. One that is on no line the command
can rewrite is now a refusal, with nothing written. Write its `target:` on a line of its own.

**What to look for.** A class renamed by an earlier release may still declare an edge at its old
name. Search each class file for `target:` followed by that name, and write the new one.
