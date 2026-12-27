### `phase settle` is not ready over a stale block on the commit, whatever you have edited beside it

**A staged or unstaged change no longer hides a wrong block (#2919).** `yidam phase settle` checks
the blocks on the commit. It skipped one whose file you had also changed, and said *Ready*. With the
baseline checked out in another worktree, the merge it printed could land that block. The phase is now
*not ready*. The reason is `blocks-read-uncommitted` where an uncommitted file explains the block,
and `blocks-stale-over-edits` otherwise. `settle --merge` refused these already. It now exits 1 for
them, not 2.

**A submodule is read.** `settle` and `yidam run` generate blocks in a temporary checkout, and a
submodule was empty there. So a crate or package in one could make a phase *not ready* for good.
Its files are now read, at the commit yours records.

**A position on a remote named like `team/origin` is found (#2921).** `settle --baseline main` was
accepted for a phase opened from an `ma/<name>` that only such a remote holds. It is now refused, as
for any other remote. `yidam phases` and `yidam status` now count the phases such a remote
holds, so a number in a REGEN block can rise.

**What to do.** Where `settle` names an edited file, commit or stash it, then settle again. Run
`yidam regen` if a remote of yours has a slash in its name.
