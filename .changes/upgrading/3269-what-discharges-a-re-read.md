### A sweep or a rename no longer counts as reading a source again

**`yidam due` can list more nodes under `superseded`, with no change in your corpus (#3269, #3075).**
The clock lists the nodes citing a source that gained a new version. Any later commit to a node used
to clear it. So a `fix:` over every node cleared the whole list, and `yidam rename` cleared the node
it moved.

The commit's verb now decides. An epistemic verb such as `revise:` clears a node, and so does
`extract:`. So does a verb outside the vocabulary, or a subject with none. Any other operational
verb does not, such as `fix:`, `regen:` or `migrate:`. A commit that adds the node clears it whatever
its verb. Renames are followed, so a node keeps its debt and its readings under a new name. The nodes
listed through [`[due] rests_on`](configuration.md#due-rests_on) follow the same rule.

**`yidam due --strict` can start to fail** where `[due] superseded_after` is set. Run this before and
after you upgrade, and compare the counts:

```sh
yidam due
```

The `superseded` line gives the count. With the key set, the nodes and the remedy are below it. The
text stops at 20 nodes, and `yidam due --format json` lists them all. To see why one is listed, read its
commits since the source changed:

```sh
git log --follow --format='%h %as %s' -- .yidam/corpus/claim/a.yml
```

**To clear a node**, read the source again and edit the node, then commit it as `revise:`. Where the
claim still holds, say so in the edit. Were the nodes read when the sweep was made? Then one `revise:`
commit that edits each of them records it.
