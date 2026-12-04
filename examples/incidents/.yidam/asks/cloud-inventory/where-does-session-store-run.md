---
pin: e2aa2d38
status: open
---
# Which instance does `session-store` run on, if any?

`service/session-store` is in three of the four incidents here. The inventory holds two compute
instances, an API host and a CI runner, and neither is a cache. So either `session-store` is a
managed service the inventory does not model, or it runs on an instance the inventory has not
imported.

Asked of the inventory as a whole rather than of a node, because the answer may be that no node
exists. Which of the two it is decides whether the eviction in May was an instance event or a
provider's.
