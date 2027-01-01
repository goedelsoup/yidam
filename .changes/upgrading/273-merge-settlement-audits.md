### Scope checks include merge settlements

In collective repositories, `yidam lint` now checks resolutions recorded in merge commits, even after record deletion.
A merge can inherit a node or edge from any parent.
Only additions absent from every parent need new evidence from participating electors.
Combining edits to an existing node without adding edges does not require another scope record.

A record moved during a merge keeps its original settlement.
Draft records and deletions rejected by the merge no longer change which settlement lint checks.

Run `yidam lint --warn` in a full clone with the participating branches.
Compare new `resolution-scope-unheld` findings with each parent using `git show -m <commit>`.
For `resolution-scope-unverifiable`, check the original resolution record and the recorded tips.
Preserve historical records when reviewing earlier findings.
