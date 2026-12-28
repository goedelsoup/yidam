### `yidam migrate class` and `merge` keep a nested node's path

**A node in a directory below its class keeps that directory (#3046).** Before, `migrate class a e`
moved `a/b/x.yml` to `e/x.yml`. It now moves it to `e/b/x.yml`. `migrate merge` had the same fault.

- **Two nodes of one file name went to one path.** `class` exited 0 and only the last was left. `merge`
  stopped partway, with each file kept in its record.
- **Links to a nested node broke.** `class` rewrote them to the path the node should have had.
- `split` already kept the path. It no longer leaves an empty directory behind.
- `merge` now names both files where the two classes have an instance at one path.

**What to do.** Nothing, unless a class you renamed or merged had nodes in directories below it. If one
did, run `yidam lint`, which reports each broken link. To find a lost node, look in the migration's
commit for a deleted file that no `moved-from:` line names. Then restore it with `git`.
