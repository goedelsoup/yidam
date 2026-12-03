### The graph reads fetched dependencies by the names `tonpa.lock` holds

**A fetched copy under `.yidam/tonpa/` is read only when `tonpa.lock` names it (#1995).**

Before, the graph read every directory under `.yidam/tonpa/` that held a `manifest.yml`.
A copy made or renamed by hand was queried and cited, though `yidam tonpa verify` never checked it.
Now `query --across`, `lint` citations and every other reader take the names from `tonpa.lock`.
A copy the lock does not name is not read, and a citation into it reads as not installed.
Path dependencies are unchanged: they are still read from `tonpa.toml`.

**What changes for you: add a copy you still want with `yidam tonpa add`.**
`add` fetches the bundle, writes the lock entry and installs the copy under the name you give.

**A `tonpa.lock` that does not load now stops a command that reads the dependency set.**
`yidam query`, `yidam lint` and `yidam check-diff` exit 1.
The error is one line that names `tonpa.lock`.
Before, such a lock read as no fetched dependencies, and answers silently left them out.
`yidam serve` refuses to start on such a lock.
`yidam doctor` still reports it as a failed check when `tonpa.toml` declares a dependency.
A missing `tonpa.lock` is not an error: it means no fetched dependencies.

**A dependency's name is the lock's spelling, not the disk's.**
On a disk that folds letter case, `Org/x` then `org/y` share one `Org/` directory.
The second was read as `Org/y`, a name nothing declared.
It now reads as `org/y`, as the lock spells it.
