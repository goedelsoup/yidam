### `yidam regen --resolve` settles a merge conflict inside a REGEN block

**Two branches that each add a node no longer need a hand-edited index (#2538).**
Run `yidam regen --resolve` during the merge. It regenerates each block in conflict and leaves
every other conflict as it was. It stages nothing.
[Troubleshooting](troubleshooting.md#a-merge-conflicts-inside-a-regen-block) shows the steps.

**Your `AGENTS.md` does not name it yet.** That file is installed once, so add this to its gate
section by hand:

```markdown
**A merge conflict inside a REGEN block** is right on neither side. Resolve and `git add` any
conflicted node first, then run `yidam regen --resolve`: it regenerates those blocks and lists
every conflict it left for you. It stages nothing.
```

**A practice block refreshed during a merge now reads both parents.** It read HEAD alone, so it
could be stale in the commit that carried it.
