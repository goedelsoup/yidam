### The SDKs mask a node's finding records

**A REGEN block quoted in a finding record is no longer a block to the SDKs (#2378).**
Each SDK has `mask_findings`, which blanks a document's top-level `yidam:` block and keeps every index.
Each has `update_node_regen`, which writes a node file's REGEN blocks as the CLI does.

`scan_markers`, `parse_markers` and `update_regen` are unchanged and read every character they are given.
A caller that passes them a node file's text should mask it first, or write with `update_node_regen`.
Before this, `update_regen` wrote a value into a record's `detail`, and the record no longer matched its id.

The CLI's regen behaviour is unchanged: it now calls the same functions in yidam-core.
yidam-core is 0.22.0, and the TypeScript and Python SDKs are 0.18.0.
The parity suite is 0.31.0.
