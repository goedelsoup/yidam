### The `--staged` gates read a submodule

**A crate or package in a submodule no longer refuses every commit (#2946).** A `crates-index` or
`packages-index` block can list one. `regen --check --staged` then called that block stale.
A pre-commit hook then stopped each commit, and `yidam regen --commit` did not clear it.
`regen --check`, `lint` and `graph-check` with `--staged` now read the files of a submodule that is
checked out here. They read it at the commit in the index, not the one it stands at.

**Stage the submodule with its block.** Where you moved a submodule and did not stage it, the staged
check still reads the old commit. Run `git add` on both.

**Nothing is fetched.** Your clone may lack the commit in the index, or some of its files. The gate then
runs without them and prints a warning on stderr. Run `git submodule update`, then run the gate again.

**`submodule.recurse=true` no longer stops a `--staged` gate.** It failed with *not a git repository*,
exit code 2.

**It takes longer.** Each gate writes out the files of every submodule that is checked out here.
