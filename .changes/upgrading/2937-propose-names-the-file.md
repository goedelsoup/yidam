### `propose` writes a question into the file, where the finding names a line

**`yidam propose` no longer adds a file named after a line (#2937).** Some checks name a finding by
its line, such as `.yidam/decisions/d.md:7`. `propose` took that for a path. Its `open:` commit added
a file called `d.md:7`, and `d.md` did not change. The question now goes into `d.md`. `lint` still
names the line, and a baseline does not change.

| What changed | Before | Now |
|---|---|---|
| `node` and `paths` of such a draft, and its `Finding:` trailer | `.yidam/decisions/d.md:7` | `.yidam/decisions/d.md` |
| Two findings of one check on two lines of a file | A draft for each | One question, about the first |
| A `declines:` entry whose `node:` names a line | Held back that line's draft | Holds back the question of that check on the file |

**Some findings are now listed as skipped, with the reason.** `propose` used to commit a file or a
record for them that nothing read:

- The finding is on no file committed under `.yidam/`. A file in `docs/` is one, and so is a branch.
- The record would not be read back from the file. Markdown with no frontmatter is one, and so is a
  file whose YAML does not parse.

**`propose accept` takes these drafts.** The question adds lines above the finding, so `lint` then
gives another line. `accept` counts such findings by file, and does not blame the draft. A baseline
entry on a line that moved goes stale, and the run says to bless.

**What to do.** Look for a file an earlier release added:

```sh
git ls-files -z .yidam | tr '\0' '\n' | grep -E ':[0-9]+$'
```

Delete each one that holds only a `yidam:` block. Delete an open `propose/*` branch that adds one, and
run `yidam propose` again.
