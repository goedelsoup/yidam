### A link resolves to the same node everywhere

**The exports, `yidam pack`, MCP and the warehouse resolve a link the way `yidam lint` does (#1637).**

Only a link that leaves the corpus directory and comes back, an absolute target, or a `\` is affected.
A link written `../../corpus/a/x.yml` in `.yidam/corpus/a/n.yml` now reaches node `a/x`.
Before, those readers kept it as written, and no edge was drawn.
An absolute target such as `/abs.yml` is now kept as written, and no longer read as `a/abs`.
On macOS and Linux, a `\` in a target is now a `/` in the id, so `b\x.yml` reaches `a/b/x`.
A link that leaves the corpus and stays out, such as a catalog link, is kept as written, as before.
