### `yidam lint` warns on an edge key outside the edge shape

An edge key other than `target`, `relationship`, `note`, `claim_tag` and `source` passed every check.
`yidam lint` now reports it as `edge-key-undeclared`, a warning that does not gate.
No tool ever read such a key, so remove it, or move what it said into a node of its own.
`yidam graph-check` is unchanged.
