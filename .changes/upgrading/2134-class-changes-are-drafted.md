### `propose` can draft a change to a class

**`yidam propose` now drafts `revise:` commits that add a declaration to a class (#2134, RFC-0096).**
It drafts a relationship to declare, a set to close with `values:`, or `edge_policy: characteristic`.
It does so only under a new key, [`[propose] revise_class_after`](configuration.md#propose-revise_class_after).

**What changes for you: nothing is drafted until you declare the key.**
`yidam fit` prints one new list, of sets a description holds and `values:` does not.
A consumer of `propose` JSON sees two new fields, `withheld` and `revise_class_after`.
Its `verb` can now be `revise`.
The MCP contract is 0.62.0.

**To decline a draft, name it under `declines:` in a decision record.**
`propose` does not draft it again, and lists it with that record.

**Declare the key only once every reader has this release.**
An older binary refuses a `config.toml` that holds a key it does not know.

The Claude Code plugin gains a skill, `revising-a-class`, that runs the whole dialogue.

**`propose` no longer drops a finding when two of its commits touch one file.**
Each commit was drafted from the file on disk, so the later one took the earlier one's record out.
Now each starts from what the commit before it left.
This affects any corpus where two checks gate on one node, with or without the new key.
**If you merged such a branch, run `yidam propose` again:** it drafts whatever is still failing and unrecorded.
