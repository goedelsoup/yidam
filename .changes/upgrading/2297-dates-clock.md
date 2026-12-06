### `due` gains a ninth clock, for a date a node carries

**`yidam due` now reads a `dates` clock, declared under `[[due.dates]]` (#2297, RFC-0090).**
A table names a class, a `date` property on it and `within`, a count of days.
A node is owed when its date is on or before today plus `within`.
A date already past stays owed until a commit moves it, removes it or ends the instance.
[`[[due.dates]]`](configuration.md#duedates) has the keys and the rules.

**What changes for you: one more row, and nothing is owed until you declare a table.**
The new row reads `undeclared`, and `due` counts one more clock with no interval.
A consumer that counted the clocks in `due` or `cycle` JSON now sees nine.
`yidam cluster admit` never admits a run on this clock, because no run moves a date.

**Declare the table only once every reader has this release.**
An older binary refuses a `config.toml` that holds a key it does not know.
