### MCP propose refusal names no --force

**The MCP `propose` tool no longer advises `--force` when its branch already exists (#2159).**

The tool takes no `force`, so the refusal names the review command instead.
It says replacing or rejecting the branch is a person's act: merge it or delete it.
The refusal still begins `propose-refused`, and the CLI text is unchanged.
