### `yidam record --node <id>` lists the calls that reached a node

**After you withdraw or revise a node, ask which recorded calls returned it or asked for it (#2303).**
Each comes with its time, the commit served, the tool and the outcome. It needs the record that
`[serve] record = true` keeps, and searches the file already there, older lines included.

**The list is a lower bound, and says so.** Some calls may have returned the node and cannot be
matched. A `claims` with no filter is one. Those are counted by tool.
[The reference](cli-reference.md#serving-the-domain-computer) has the rest.

Nothing new is recorded, and what `yidam record --fold` commits does not change.
