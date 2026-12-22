---
kind: constraint
---

# Every evidence record declares its own ttl_days

An annual calibration certificate and a design document do not age alike, and a test report
against a rig that has since been rebuilt may be stale in a month. Give each catalog entry its own
`ttl_days:`, and keep the corpus-wide `[catalog] ttl_days` for the common case only.

A record's age is a fact about the record and the world, and not about the corpus: it is the
number of days since someone looked, against the number the owner said was acceptable. That
answers when evidence is expired without anyone having to remember. `lint` reports each expired
record as `catalog-expired`, with the evidence nodes that rest on it, and `due` carries the same
join on its catalog clock.

An expiry does not claim the record is wrong. It claims nobody has looked. Do not let the tag
change when a record expires: the node stays `[verified]` as to what the record said, and the
expiry is its own finding.
