### A pinned path inside a larger repository no longer takes that repository's identity or files

**This affects a dependency pinned with `rev` whose `path` is a directory inside a repository.** A
sibling that is a repository of its own sees no change.

For such a dependency, `yidam tonpa` read some things from the top of the repository. They now come
from the dependency's own directory:

- **An `export` could be the wrong file.** With `pack.txt` in both places, the one at the top was
  unpacked and locked. With `pack.txt` in the dependency alone, the export was refused.
- **The corpus mode came from the top.** A projection was read as authored, or the reverse.
- **The genesis was the repository's.** Every corpus in that repository was given the same one. A
  nested corpus has no genesis, so all three identity fields are now `null`.

**What to do.** If you declare an `export` for such a dependency, remove it and add it again:

```sh
yidam tonpa remove <name>
yidam tonpa add ../repository/corpus@<rev> --name <name> --export <file>
```

Until you do, a fresh `yidam tonpa install` fails if the locked export was the wrong file. It says the
export does not match `tonpa.lock`. `tonpa verify` checks only the copy on disk, so it still passes.

Without an `export`, delete `.yidam/tonpa/<name>/` and run `yidam tonpa install`. That corrects the
identity in the copy's `manifest.yml`.
