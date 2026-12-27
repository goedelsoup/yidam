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

**The commit alone decides.** `settle` runs `regen` in a temporary checkout of the commit, every time.
It used to look for uncommitted files that a block might count, and it missed some. A `package.json`
was one, and so was anything git ignores. The files here now only explain the answer. Where none does,
`settle` says that it cannot tell which file a block counted.

**It takes longer.** Each `settle` makes that checkout, which took 0.8 seconds on a large repository.

**A shallow clone now stops `settle` with an error, exit code 2.** The check needs the whole history.
Only a commit with no REGEN block is settled there. A CI job that runs `settle` needs a full checkout.
For `actions/checkout`, set `fetch-depth: 0`.

**A new reason: `blocks-not-checked`.** Where git's directory cannot be written, `settle` can check
nothing. It used to say *Ready*. The phase is now *not ready*, and the text says why.

**A marker that no generator writes is read from the commit.** Deleting it in your checkout is not
enough. Commit the deletion.

**A sparse checkout is checked whole.** `settle`, `yidam run` and the `--staged` gates read the files
that yours leaves out. `settle` does not write one of those files. Where a stale block is in one,
the phase is *not ready*. Run `git sparse-checkout disable`, then settle again.

**Line endings make no block stale.** With `core.autocrlf=true`, `regen --check` failed in a fresh clone
over blocks that were right. It now passes, and `settle` agrees with it.

**What to do.** Where `settle` names an edited file, commit or stash it, then settle again. Where it names
only a block, look for a file that git ignores. Commit it or move it, then settle again. In a
shallow clone, run `git fetch --unshallow` first.
