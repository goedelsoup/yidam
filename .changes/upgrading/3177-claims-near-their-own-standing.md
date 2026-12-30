### `yidam claims` lists a tagged sentence it left out near the node's own standing

**A node can show one more claim than before (#3177).** A property such as `claim_tag: open` was
placed at the first `open` in the file. The next `[open]` sentence after that word was then taken
for the property and left out. Now only the property's own tag is taken for it. The count from
`yidam claims` agrees with the one from `yidam status`, which did not change.

The MCP tool `claims`, `yidam diff` and the web export read the same list. Where a node holds
several claims, the property is now listed at its own place in the file.
