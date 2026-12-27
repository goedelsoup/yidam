### The `--staged` gates read a submodule

**A crate or package in a submodule no longer refuses every commit (#2946).** A `crates-index` or
`packages-index` block can list one. `regen --check --staged` then called that block stale.
A pre-commit hook then stopped each commit, and `yidam regen --commit` did not clear it.
`regen --check`, `lint` and `graph-check` with `--staged` now read the files of a submodule that is
checked out here. They read it at the commit in the index, not the one it stands at.

**Stage the submodule with its block.** Where you moved a submodule and did not stage it, the staged
check still reads the old commit. Run `git add` on both.

**A submodule that cannot be read stops the check where a block reads it.** Your clone may lack the
commit in the index, or some of its files. `regen --check --staged` then exits 2, and names the
submodule and the block. Where no block reads there, the gate prints a warning on stderr and goes on.

**Nothing is fetched for a submodule.** Check it out whole at the commit in the index, then run the
gate again. `git submodule update --init` often does that. In a partial or sparse submodule it may
leave files out. Run `git sparse-checkout disable` in that submodule. A git older than 2.44 may still fetch
a file that a partial clone lacks.

**`submodule.recurse=true` no longer stops a `--staged` gate.** It failed with *not a git repository*,
exit code 2.

**It takes longer.** Each gate writes out the files of every submodule that is checked out here.
