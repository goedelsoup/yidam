### No segment of a dependency name starts with a dot

**`yidam tonpa add` refuses a dependency name with a segment that starts with a dot, at any depth (#2000).**

Before, only the first segment was checked, so `org/.kept` or `a/.b/c` was accepted.
It installed, was locked, and passed `yidam tonpa verify`.
The graph never read it, because a directory whose name starts with a dot is never read as a dependency.
Now `org/.kept`, `a/.b/c` and `a/b/.c` are refused, as `.kept` already was.
A dot inside or after a segment is still fine: `org/k.ept`, `org/kept.` and `a.b/c`.
`add` refuses before it fetches or writes anything.

**What changes for you: such a name already in `tonpa.toml` or `tonpa.lock` is an error.**
It is refused where those files are read, and the error names the file and the name on one line.
Every `tonpa` subcommand that reads the file refuses to run, and so does `yidam lint`.
A fetched or pinned dependency under such a name was never read, so nothing is lost by renaming it.
A path dependency that is not pinned was read, under that name.
Its `tonpa.toml` now fails to load until you rename the table there, and that is the only edit it needs.
After the rename, its nodes read as `org/kept::<class>/<name>`.
Pick a name without a leading dot, such as `org/kept` for `org/.kept`.
Change the name in `.yidam/tonpa.toml`.
Change the `name` of its entry in `.yidam/tonpa/tonpa.lock` to match.
Rename the directory `.yidam/tonpa/org/.kept` to `.yidam/tonpa/org/kept`.
Then run `yidam tonpa verify`.
