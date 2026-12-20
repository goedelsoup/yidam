### MCP `list_nodes` answers a page, with descriptions cut to their first paragraph

`list_nodes` returns at most 50 nodes unless `limit` says otherwise.
`offset` skips that many matching nodes, in corpus order.
The answer adds `returned`, `total` and `next_offset`, which is null on the last page.

Each description is now its first paragraph, folded to one line.
Pass `descriptions: "whole"` for the description as written, or read the node with `get_node`.

A client that read every node in one call must now page with `next_offset`.
A `limit` of at least `total` also returns every node.
The `yidam://corpus/<class>` resource is unchanged and still lists every node in full.
The MCP contract is 0.55.0.
