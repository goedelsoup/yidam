### A reference to a renamed node says where the node is now

One branch renames a node, and another links to its old name. Each branch passes `yidam lint`.
After the merge the link points at nothing. `yidam lint` now reads the node's `moved-from:` and adds its
present path to the finding:

```text
target does not exist: ../gage/outlet.yml; the node is now at `.yidam/corpus/gage/mouth.yml`
```

`yidam lint --fix` rewrites the reference. Preview it, apply it, then read the diff:

```sh
yidam lint --fix --dry-run
yidam lint --fix
git diff
```

This covers `dangling-edge`, `broken-prose-link`, `local-citation-unresolved`, `reference-unresolved`,
`question-cite-unresolved` and `goal-node-missing`. The same checks fail as before, and no reference
resolves through an old name. [The reference](cli-reference.md#checks-and-gates) says when there is no repair.

- **A link in a REGEN block has no repair.** Run `yidam regen`, which writes the block again.
- **Your baseline needs no edit.** An entry with the old words still matches its finding.
- **A repaired finding leaves its baseline entry stale.** `yidam lint --fix` lists those entries. Remove
  them, or run `yidam lint --bless`.
- **A script that compares the whole `detail` text** of these findings can need a change.
