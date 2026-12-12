### Relationships that name one acyclic group are walked as one order

**An edge may write `acyclic: <group>` in place of `acyclic: true` (#2382).**
Every relationship naming one group is walked by `edge-cycle` as one graph.
A loop through two of them is one finding, and it names both.
A group name is kebab-case, such as `prerequisite`.
The words `yes`, `no`, `on`, `off`, `y` and `n` name no group.
Any other string reads as absent, as before.

`true` is a group of one, so every existing finding stands.
Two relationships that each say `true` are still walked apart.
Never put a relationship and its inverse in one group.
They loop by construction.

`yidam graph --format json` and `licensed_edges` carry the group's name as `acyclic`.
They still carry `true` where the edge says `true`.
A client that read `acyclic` as a boolean may now meet a string.
The MCP contract is 0.52.0.
The SDKs gain `acyclic_group`: yidam-core 0.23.0, and the TypeScript and Python SDKs 0.19.0.
The parity suite is 0.32.0.
