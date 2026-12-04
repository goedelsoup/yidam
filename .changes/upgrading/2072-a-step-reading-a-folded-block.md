### A step that reads a block its own commit refreshes is fresh after the run

**`yidam run` invokes a step again when its commit's REGEN fold rewrites a file the step reads (#2072).**

Before, the receipt named that file as it stood before the fold.
`yidam doctor` then reported the step stale as of the commit that ran it.
The next run invoked it again, reproduced the receipt, and wrote a note.
Now the second invocation reads the file as the commit lands it, and that receipt is the one committed.
A block that moves with every receipt cannot settle, and the run names the file to leave out.

**What changes for you: nothing to do.**
If you narrowed a step's `reads` to leave out a file holding a REGEN block, you may widen it again.
A run of such a step may invoke it more than once.
