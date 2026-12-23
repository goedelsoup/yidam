### A proposal is reviewed with `propose list` and `propose accept`

**`yidam propose list` shows every open `propose/*` branch (#2537).** It gives each draft's verb and
files, and says whether the branch still holds the commit it was drafted from.

**`yidam propose accept <commit>...` takes the drafts you name and runs the gate.** A conflict or a
new failure takes none of them, and your branch stays where it was.
[The reference](cli-reference.md#reviewing-what-propose-drafted) has each case.

**Deleting a proposal branch does not refuse a draft.** It comes back at the next `HEAD`.
To refuse one for good, name it under `declines:` in a decision record:

```yaml
declines:
  - node: .yidam/corpus/concept/low-flow.yml
    finding: orphan-in
```

Class changes are declined as before. An entry under `declines:` that cannot be read is now always
reported. Before, only a corpus that sets `[propose] revise_class_after` saw it.

In `propose` JSON, `withheld` now lists declined findings beside declined class changes.
An older binary ignores a `node:` entry, and drafts the finding again.
Do nothing if you do not use `propose`.
