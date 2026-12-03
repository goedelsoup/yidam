### A fetched dependency under a nested name is read

**The graph reads a fetched dependency installed under a nested name such as `org/up` (#1992).**

Before, only the directories directly under `.yidam/tonpa/` were read as dependencies.
A copy at `.yidam/tonpa/org/up/` was installed, locked and verified, and then ignored.
Now the read walks down from `.yidam/tonpa/` and stops at each directory holding a `manifest.yml`.
That directory is a dependency named by its path, such as `org/up`.
A directory whose name starts with a dot is skipped at any depth.
A path dependency of the same name still wins over a fetched copy.

**What changes for you: a nested dependency's nodes now appear wherever dependencies are read.**
`query --across` lists them as `org/up::<class>/<name>`.
`yidam lint` now checks citations into `org/up`.
A citation it used to call not installed may now report a missing node or a moved span.
