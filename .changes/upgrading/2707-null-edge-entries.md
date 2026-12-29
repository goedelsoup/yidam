### `yidam lint` reads a null edge entry as no edge

**A null entry under a class's `edges:` is no longer an edge (#2707).** A `-` with nothing after it
used to read as an edge with no relationship, no target and no direction. `orphan-in` then stopped
exempting the class's instances, and no finding named the dash. The SDKs never read it as an edge.

- A `target:` that is null is now no target. Before, `target: ~` named a class called `~`.
- A class file with either form parses as it did. No `malformed-yaml` message changes.

**What to do.** Nothing. Where a class file holds a stray `-`, `orphan-in` may report fewer nodes.
