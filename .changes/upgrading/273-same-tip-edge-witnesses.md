### A single elector must hold the complete edge

In collective repositories, `yidam lint` now checks both endpoints of each new edge between corpus instances.
One participating tip must contain the source, its declared relationship and the target.
A dangling link cannot borrow a target from another tip or from the settlement.

Run `yidam lint --warn` and review any new `resolution-scope-unheld` findings against the recorded tips.
For a pending resolution, have an elector commit the complete edge before synthesis.
Preserve historical records when reviewing earlier findings.
