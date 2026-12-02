### Two dependency names may not hold one another

**`yidam tonpa add` refuses a dependency name that sits under a declared one, or above one (#1991).**

A dependency named `a/b` installs at `.yidam/tonpa/a/b/`, inside the directory of one named `a`.
Before, `tonpa add`, `tonpa update` and `tonpa remove` of `a` replaced or deleted that directory, and the copy of `a/b` with it.
`tonpa.toml` and `tonpa.lock` went on naming `a/b`, and `tonpa verify` failed.
Names are compared by whole `/`-separated segments, exactly.
`a` and `a/b/c` overlap; `a` and `ab` do not, nor `a/b` and `a/c`.
`add` refuses before it fetches or writes anything, for a fetched dependency and a path dependency alike.
It checks the names in `tonpa.lock` as well as those in `tonpa.toml`.

**What changes for you: a `tonpa.toml` or `tonpa.lock` that already holds such a pair is an error.**
It is refused where the file is read, as a file that does not parse is.
The error names the file and both names on one line.
The `tonpa` subcommands that read the file refuse to run, `tonpa remove` included.
So the file has to be edited by hand.
Rename one of the two dependencies in both files, then run `yidam tonpa install`.
