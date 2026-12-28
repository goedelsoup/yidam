### The `--staged` gates refuse a corpus in a submodule that they cannot read

**`lint`, `graph-check` and `regen --check` with `--staged` no longer pass there (#2995).** Your `.yidam` can be
a submodule, and your clone may lack the commit in the index. Each gate then checked an empty directory
and exited 0, with a warning at most. `regen --check` did so where no block reads the corpus.
Each now exits 2 and names the submodule.

**The same holds in three more cases.** The submodule was never checked out, or it holds
`.yidam/corpus` alone. Or a partial clone lacks some of the corpus files.

**What to do.** Run `git submodule update --init` with the path that the refusal names. Or run the gate
without `--staged`, which reads the working tree. A submodule inside another is never read for a
staged run, so only the second helps there.

**A new linked worktree starts with no submodule checked out.** A pre-commit hook that runs these gates stops
each commit there. Run `git submodule update --init` in the worktree first.

Any other submodule that cannot be read is treated as before.
