### MCP `retrieve` and `yidam retrieve` answer each hit with a snippet

Each hit's `text` is now about 320 characters around the first query word it contains.
Every row carries `snippet`, true where its text was cut.
Pass `text: "passage"`, or `yidam retrieve --text passage`, for the whole passage as before.
A hit from another corpus sharing the index keeps its whole passage.

A client that quoted a hit's `text` as the node's content should read the node with `get_node` or `yidam show`.
The MCP contract is 0.58.0.
