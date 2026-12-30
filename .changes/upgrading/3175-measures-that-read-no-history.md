### `score`, `kuten check` and `practice` stop when git cannot give them the history

**Check any script that reads these three commands (#3175).** Each took a `git log` that failed as
a history with no commits, and exited 0. Each now exits 2 with git's reason and prints no counts:

- `score` says that git could not be asked for the commits in the range.
- `kuten check` says so of the repository's commits, in both formats.
- `practice` and `regen practice` say so of the history `PRACTICE.md` reads. The file is not
  written.

**A checked-out branch whose ref file is broken now counts as a failure too.** That holds for every
command that says when git could not be asked. Before, the branch read as one with no commit yet,
and `replay` exited 0. The message names the ref file to delete and says how to put the branch back.

A directory that is no repository, a repository with no commit and a shallow clone read as before.
