### `doubt` refuses the same words, for a reason that is true again

**The MCP contract's note for `doubt` is reworded, and the contract moves from 0.50.0 to 0.50.1 (#2371).**
The tool refuses words that hold an evidence tag, a markdown link or a bare URL.
The note said the gate would count such words as the node's own.
Since #2360 the gate skips the `yidam:` key, so it counts none of them.
The refusal stays because a reviewer and every later reader still see the words.
The note now says so, and says the count is taken over the node's whole text.

**What changes for you: nothing, unless you wrote your own server.**
The tool's arguments, answers and refusals are unchanged.
A server that measures with scanners that skip the `yidam:` key refuses nothing.
It must count the whole text, as the two refusal cases under `cases/doubt/` require.
