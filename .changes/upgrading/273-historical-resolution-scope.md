### Scope checks use the original resolution record

For collective repositories, `yidam lint` now checks records committed at `HEAD`, including files removed only from the working tree.
It reads `tips:` and `What remains open` from the commit that first added each record.
Later edits, renames and restorations no longer change the evidence used for that settlement.

Run `yidam lint --warn` and review any changed `resolution-scope-unheld` findings against the original commit.
For `resolution-scope-unverifiable`, fetch missing history and the participating branches.
A symbolic reference such as `HEAD` cannot establish which tip was read.
Record commit hashes when settling a resolution. Preserve historical records and document corrections separately.
