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

**Every kind of untracked file is looked at.** `settle` looked only at Markdown, YAML and TOML files.
So it missed a `package.json` that `packages-index` had counted. It also names a tracked file that you
edited, moved or deleted, where that explains the block.

**A shallow clone can now stop `settle` with an error.** One edited tracked file, or one untracked file
of any kind, is enough. The check needs the whole history.

**What to do.** Where `settle` names an edited file, commit or stash it, then settle again. In a shallow
clone, run `git fetch --unshallow` first.
