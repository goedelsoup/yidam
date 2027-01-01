### Scope checks follow renamed subjects of outgoing links

In collective repositories, `yidam lint` now checks a new outgoing link under the subject's destination path at each participating tip.
If that tip lacks the destination, the earlier path can supply the link when Git detects a rename.
If any merge parent held both nodes, the link cannot pass from one to the other by similarity.

Run `yidam lint --warn` and review changed `resolution-scope-unheld` findings against the recorded tips.
For a pending resolution, have one elector commit the link on the intended subject with its target present.
Preserve historical settlement records.
