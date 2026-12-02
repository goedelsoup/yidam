### `tonpa install` and `update` go on past a fetched dependency that fails

**`yidam tonpa install` and `tonpa update` now save what moved when a fetched dependency fails, and try the rest (#1979).**

Before, a fetched dependency that failed stopped the command at once.
Pins already moved on disk were then missing from `tonpa.lock` and `tonpa.toml`.
`tonpa verify` then failed those pins with a hash mismatch.
A corrected node count was printed and not saved.
Now a fetched dependency that fails is handled as a pinned path that fails is.
The command prints `FAIL <name>: <cause>` on stderr and goes on to the next dependency.
It saves the lock, and for `update` the declaration, for every dependency that moved.
It then exits non-zero with `could not install: <names>` or `could not update: <names>`.

**What changes for you: the top-level error names the dependency, and the cause is on the `FAIL` line.**
A script that matched the fetch error in the `Error:` line should match the `FAIL` line instead.
Dependencies after the failing one are now installed or updated in the same run.
