### A `tonpa.toml` that does not load stops the graph's readers

**A `tonpa.toml` that does not load now stops a command that reads the dependency set (#2003).**

Before, such a file read as no path dependencies.
`yidam query --across` answered without them, exited 0 and printed no warning.
Now `yidam query`, `count`, `pack`, `estimate`, `check-diff` and `serve` exit 1.
They already did so over such a `tonpa.lock`.
The error is the one line `yidam lint` and `yidam tonpa verify` already print, naming `tonpa.toml`.
A syntax error and a refused dependency name are treated alike.

**What changes for you: fix the line the error names.**
A missing `tonpa.toml` is not an error: it means no dependencies are declared.
`yidam doctor` still reports such a file as a failed check.
