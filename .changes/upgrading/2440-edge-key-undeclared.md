### `yidam lint` warns on an edge key outside the edge shape

An edge may carry `target`, `relationship`, `note`, `claim_tag` and `source`.
Any other key used to pass every check.
`yidam lint` now reports it as `edge-key-undeclared`, a warning that does not gate.
No tool ever read such a key.
Remove it, or move what it said into a node of its own.
`yidam graph-check` is unchanged.
