---
kind: hint
---

# A goal is an inference until the evidence is read, and the count of what it rests on is a predicate

Consider tagging a goal `[inference]` and not `[verified]` until someone has read the evidence
under it against the claim. A report that a brake was tested is not a statement that the hazard
is controlled, and a goal tagged `[verified]` that cites nothing of its own is reported by
`lint` as `verified-unsourced`.

Consider naming the edge from goal to evidence for what it is, `solved-by`, and using a
distinct relationship for each kind of link. The count of one relationship is then a query
predicate: `goal[#solved-by=1]` is the set of goals resting on a single piece of evidence, and
`goal[#solved-by=0]` is the set citing no evidence directly. That set includes goals argued
through a strategy, so it is not the set resting on none. Both come back from one command, where
a corpus that wanted to ask the same once per goal would need a query for each.

Count a relationship you named for the purpose. A count over a general `related-to` edge reads
as a number and means nothing.
