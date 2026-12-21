### The MCP `claims` tool names the decision records a claim rests on

Each `claims` item gains an always-present `decisions` array.
It holds the ids of the decision records the claim's node rests on.
It is `[]` when the node rests on none.
A claim that rests on a record alone has `sources: []` and a non-empty `decisions`.
`sources` still holds catalog entries only.
The MCP contract is 0.60.0.
