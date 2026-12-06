### A server that serves `act` also serves `doubt`

**The `act` tier has a third tool, `doubt`, since MCP contract 0.50.0 (#2304).**
An agent reading a node calls it with the node and its own words. The server writes one
`open:` commit on a `propose/doubt/<head>` branch. The commit records those words under the
node's `yidam:` key. Nothing merges, and the checkout does not move.
[The MCP server](mcp-server.md) says what the tool may write.

**What changes for you: a corpus with `[serve] act` set gains this tool with no edit.**
Before, the tier wrote only what the corpus's own lint findings say. Now it also writes a
caller's words, bounded to one line of 500 characters. Review a `propose/doubt/` branch as you
review any proposal. Delete the branch to reject it.

Once merged, the question stays on the node until a person removes it. `yidam propose` never
drafts a `close:` for one. Where `[cluster] max_open_proposals` is set, a doubt branch counts
against it.
