### `tonpa add org/repo` declares the latest release's tag

**`add org/repo` writes the release's `tag` and locks `releases/download/<tag>/bundle.yiz` (#2327).**
It used to lock `releases/latest`, which serves new bytes after every release. A fresh clone
then failed `install` with a hash mismatch.

**`update` now moves an `org/repo` dependency to the latest release, even one declared at a tag.**
It rewrites `tag` and the lock together. To hold a dependency, leave it out of `update`.

**What changes for you: run `yidam tonpa status`.** A dependency marked `[moving]` was locked at
`releases/latest`. Run `yidam tonpa update <name>` to pin its tag, then commit both files.
