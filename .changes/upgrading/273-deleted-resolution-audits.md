### Scope checks survive resolution record deletion

In collective repositories, `yidam lint` now checks past settlements even after a commit deletes their records.
Findings use the last recorded path and the evidence from the original settlement.
Moving or restoring a record keeps one audit.

Run `yidam lint --warn` in a full clone.
For a deleted path, use `git log --follow -- <path>` to find the record in history.
Review `resolution-scope-unheld` against the original settlement.
For `resolution-scope-unverifiable`, fetch missing history and participating tips.
