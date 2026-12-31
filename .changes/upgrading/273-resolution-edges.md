### A new node needs evidence for its edges

In collective repositories, `yidam lint` can now report `resolution-scope-unheld` on an earlier resolution that passed.
A participating tip may hold a new node without holding its edges.
The open-question exception also covers only the node.
An edge already counted in a node finding still appears there.

Run `yidam lint --warn` and compare each reported relationship with the tips named in the resolution.
For a pending resolution, omit the edge until a participating elector commits it.
For historical findings, preserve the original record.
Review all findings before using `yidam lint --bless` to accept inherited debt.
