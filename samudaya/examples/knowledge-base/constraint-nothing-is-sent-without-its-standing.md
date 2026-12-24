---
kind: constraint
---

# Every sentence a customer could be sent carries a claim tag

Tag every statement in a node. `[verified]` means somebody checked it and a source records the
check. `[inference]` means it was concluded from reports. `[open]` means nobody has checked.

An untagged sentence reads like a checked one, and the person receiving it cannot ask. A node
is read by an agent that answers people who never see the corpus, so the tag is the only thing
that keeps a guess from arriving as a fact.

Cite a catalog entry from the node for what is verified: the release note, the reproduction,
the ticket. Do not paste a customer's details into either.
