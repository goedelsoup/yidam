### The `--staged` gates refuse a corpus that is not staged

**`lint`, `graph-check` and `regen --check` with `--staged` no longer read the working tree (#2957).**
That happened where a corpus at the top of its repository was not in the index. The gate then
reported on files the commit would not hold. It now exits 2 and says that the corpus is not staged.

**The refusal under `--root` is corrected.** For a corpus in `sub/` that was not staged, it said that
`sub/` is not inside a git repository. It now says that the corpus there is not staged.

**A `.yidam` that is an absolute link, or a link out of the repository, is refused too.** The commit holds the link and
not the corpus. Run these gates without `--staged` there.

**What to do.** Run `git add .yidam` in the directory it names. A corpus that is staged in part is
still checked as it is staged. A commit that removes the whole corpus is refused by a hook that runs
one of these gates. Take the gate out of the hook first.
