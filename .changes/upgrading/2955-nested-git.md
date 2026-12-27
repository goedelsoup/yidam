### Files in a nested git directory are no longer read into a bundle

**This affects a corpus that holds a git repository of its own**, such as a clone at `.yidam/roles`.
The files git keeps for that repository are no longer read into a bundle.
Before, they were read as the corpus's files, which made the bundle larger. A build could also fail
when git removed a file during it.
A git directory is left out under any name. A bare clone such as `x.git` is one, and so is a `.bare`
that worktrees share. A submodule's `.git` file is left out too.

A bundle of such a corpus is smaller when it is next built, so its digest changes.
An index or embeddings archive that held a git directory changes digest too, at the next push.
No hash in a `tonpa.lock` changes. An installed dependency that holds no git directory still matches
its pin.

**A bundle's git directory is no longer unpacked.** Installing a bundle that an earlier release built
leaves it out. A bundle that would still unpack to one is refused, and what it wrote is removed.

**A pinned path dependency that holds a git directory is refused.** That is one with a `rev` whose
commit has a git directory under `.yidam/corpus` or `.yidam/roles`. The files of a bare clone are one.
Such a pin installed before.

**An installed dependency that holds a git directory is reported.** `yidam tonpa verify`,
`yidam tonpa install` and `yidam doctor` fail on it, and `yidam tonpa status` shows it. So does
`yidam tonpa update` for a pin that has not moved. Commands that check the installed copy, such as
`yidam intersect run`, refuse it. Each names what to delete. A submodule's `.git` file is not reported.

**`yidam vault pull` refuses an index or embeddings archive that holds a git directory.** An earlier
release packed one from a corpus that had it there. The index and embeddings already here are kept.

**`yidam vault push` refuses a symbolic link inside `.yidam/index` or `.yidam/embeddings`.** Before,
it packed what the link led to. Either directory may still be a link itself.

**What to do.** Build the bundle again with `yidam bundle`. If an installed dependency is
reported, delete the path that is named. For a fetched one that is the git directory alone. Keep the
`bundle.yiz` beside it. For a pinned one it is the whole copy, and `yidam tonpa install` makes it again.
If a pull is refused, build the index or embeddings again and push them again. If a pin is
refused, remove the git directory from the dependency, commit, and pin that commit. If a push names a
link, put the files in its place. A corpus with no repository inside it, and no such link, is not
affected.
