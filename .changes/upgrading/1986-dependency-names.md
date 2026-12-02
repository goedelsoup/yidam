### A dependency name stays under `.yidam/tonpa/`

**`yidam tonpa add` refuses a dependency name that would leave `.yidam/tonpa/` or take tonpa's own files (#1986).**

Before, `--name ..` unpacked the bundle into your own `.yidam/`.
`tonpa remove ..` then deleted that directory, your corpus included.
Refused now: an empty name, an absolute one, and any empty, `.` or `..` segment.
A backslash is refused on every platform; `/` is the only separator.
A name starting with a dot is refused, and so is `tonpa.lock` in any case.
`add` refuses before it fetches or writes anything.
A nested name such as `org/up` still installs at `.yidam/tonpa/org/up/`.

**What changes for you: such a name already in `tonpa.toml` or `tonpa.lock` is an error.**
It is refused where those files are read, as a file that does not parse is.
The error names the file and the name on one line.
`yidam doctor` fails its `corpora` check on it, and the `tonpa` subcommands that read the file refuse to run.
Rename the dependency in both files, then run `yidam tonpa install`.
