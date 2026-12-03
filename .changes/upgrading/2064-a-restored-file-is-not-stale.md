### A local index no longer counts a restored file as changed

**A local index's stale count now compares against the commit it was built from (#2064).**

Before, any corpus file written after the build counted, whatever its bytes.
A `git checkout --` or a branch switched away and back raised the count.
Now a file counts when it differs from the indexed commit and was written since the build.
A deleted file counts too.

**What changes for you: nothing to do.**
`yidam doctor`, `yidam index-status` and the `due` index clock may report fewer stale files.
A `[due] index_after` clock may come due later than it did.
An index with no recorded commit is still judged by modification time.
