### `yidam diff` reports an edge whose `claim_tag` changed

An edge whose `claim_tag` changed, with its target and relationship held, is now a `modified` row.
Each `edges[]` row carries `claims_changed`, zero for an added or removed edge.
Such a change was invisible before, because the node's count masks the `links:` block.
