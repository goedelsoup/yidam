### Files in a nested git directory are no longer read into a bundle

**This affects a corpus that holds a git repository of its own**, such as a clone at `.yidam/roles`.
The files git keeps for that repository are no longer read into a bundle.
Before, they were read as the corpus's files, which made the bundle larger. A build could also fail
when git removed a file during it.
A git directory is left out under any name. A bare clone such as `x.git` is one, and so is a `.bare`
that worktrees share. A submodule's `.git` file is left out too.

A bundle of such a corpus is smaller when it is next built, so its digest changes.
An index or embeddings archive that held a git directory changes digest too, at the next push.
No hash in a `tonpa.lock` changes, and an installed dependency still matches its pin.

**A bundle's git directory is no longer unpacked.** Installing a bundle that an earlier release built
leaves it out. A bundle that would still unpack to one is refused, and what it wrote is removed.
A copy that is already installed keeps it until it is installed again.

**A pinned path dependency that holds a git directory is refused.** That is one with a `rev` whose
commit has a git directory under `.yidam/corpus` or `.yidam/roles`. The files of a bare clone are one.
Such a pin installed before. The copy already installed stays as it was and still matches its lock.

**`yidam vault push` refuses a symbolic link inside `.yidam/index` or `.yidam/embeddings`.** Before,
it packed what the link led to. Either directory may still be a link itself.

**What to do.** Build the bundle again with `yidam bundle`. To clear a git directory from an installed
dependency, delete its folder under `.yidam/tonpa/` and run `yidam tonpa install`. If a pin is
refused, remove the git directory from the dependency, commit, and pin that commit. If a push names a
link, put the files in its place. A corpus with no repository inside it, and no such link, is not
affected.
