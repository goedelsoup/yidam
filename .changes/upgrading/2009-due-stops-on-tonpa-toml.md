### A `tonpa.toml` that does not load stops `due`

**`yidam due` now exits 1 beside a `.yidam/tonpa.toml` that does not load (#2009).**

Before, four of its clocks read such a file as declaring no dependencies.
A catalog entry pinned in a sibling repository went from `due` to `?`.
So `yidam due --strict` exited 0 over a repository that owed a re-read.
Now `due` prints the one line `yidam lint` prints, naming `tonpa.toml`, and no report.
`yidam cycle` and `yidam cluster admit` read the same clocks and stop the same way.
A syntax error and a refused dependency name are treated alike.

This replaces what #1665 did for `tonpa.toml`: the asks clock no longer names that file and answers.
A `tonpa.lock` that does not parse is unchanged: the asks clock still answers and names it.

**What changes for you: fix the line the error names.**
A scheduled `due --strict` now fails on such a file instead of passing.
A missing `tonpa.toml` is not an error: it means no dependencies are declared.
`yidam doctor` still reports such a file as a failed check.
