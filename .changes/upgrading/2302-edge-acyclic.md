### An edge may declare it never loops

**An edge may carry `acyclic: true`, and `edge-cycle` reports a loop over it (#2302).**
It covers the relationship in that direction, whatever the target.
The key is optional, so nothing is owed by an existing corpus.

`edge-cycle` is an error and gates.
It reports each set of nodes that reach one another by that relationship once.
A node linking to itself is a set of one.
Remove a link from the loop, or drop the key from a relationship that loops by design.

`yidam graph --format json` and `licensed_edges` carry `acyclic: true` where declared.
The MCP contract is 0.51.0.
The SDKs read the key: yidam-core 0.21.0, and the TypeScript and Python SDKs 0.17.0.
The parity suite is 0.30.0.
