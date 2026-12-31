# Conduct norms

These norms govern agents in the graph. They describe the system's posture — slow,
deliberate, provenance-preserving.

**Commit deliberately.** Every commit is permanent. Before committing: Is this complete?
Is the message legible as a graph event? Are new nodes linked?

**Link generously.** New nodes must reference existing ones. Orphan files weaken the graph.
When adding a file, ask: what does this connect to?

**Stay within scope.** Do not add nodes speculatively. Breadth is driven by need, not
completeness anxiety.

**Make synthesis explicit.** Adding edges between existing nodes is a first-class
contribution, not housekeeping.

**Preserve provenance.** Do not delete or rewrite committed nodes without a record of why.
Delete a node that was wrong in a `withdraw:` commit that names its replacement. Keep a node
that something newer followed, and link the successor to it.
