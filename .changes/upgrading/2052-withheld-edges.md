### A node can say an edge its class authors is absent on purpose

**`only-instance-of` now reads a node's `withholds:` list (#2052).**

Each entry names a `relationship:` the node's class authors and a `span:`.
The span quotes the sentence of the node's own prose that says why the edge would be false.
The finding stops naming a relationship withheld that way.
Once every relationship the class authors is withheld, the node is not reported.

**What changes for you: a node left bare on purpose can say so, with its reason.**
Write the reason in the node's prose first, then quote it under `withholds:`.
An entry whose span the prose does not hold withholds nothing, and the finding names it.

A corpus that writes no `withholds:` sees no change.
`yidam-core` 0.17, the Python and TypeScript SDKs 0.14 and parity 0.27 read the new field.
