### An instance's links are counted against its class's edge bounds

**Two checks count each instance's links against an edge's `cardinality:` (#1903).**
They count distinct nodes of a target class, leaving an instance for `out` and arriving for `in`.

`edge-cardinality-exceeded` is an error and gates.
It fires when an instance reaches more than one node through a `one` or `zero-or-one` edge.
A corpus that declares a bound its links already break fails the gate on the first lint.
Remove the extra links, or declare the bound `many` or `one-or-more`.

`edge-cardinality-unmet` warns when an instance reaches no node through a `one` or `one-or-more` edge.
It does not gate.

A class that declares no `cardinality:` sees neither check.
