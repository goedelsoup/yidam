### `propose` writes a question into the file, where the finding names a line

**`yidam propose` no longer adds a file named after a line (#2937).** Some checks name a finding by
its line, such as `.yidam/catalog/d.md:7`. `propose` took that for a path. Its `open:` commit added
a file called `d.md:7`, and `d.md` did not change. The question now goes into `d.md`. `lint` still
names the line, and a baseline does not change.

| What changed | Before | Now |
|---|---|---|
| `node` and `paths` of such a draft, and its `Finding:` trailer | `.yidam/catalog/d.md:7` | `.yidam/catalog/d.md` |
| Two findings of one check on two lines of a file | A draft for each | One question, about the first |
| A `declines:` entry whose `node:` names a line | Held back that line's draft | Holds back the question of that check on the file |

**Some findings are now listed as skipped, with the reason:**

- The finding is on no file committed under `.yidam/`. A file in `docs/` is one, and so is a branch.
- The file is not a node, a class or a catalog entry. A decision record is one. Nothing closes a
  question there, and `yidam cluster land` refuses the draft.
- The record would not be read back from the file. Markdown with no frontmatter is one, and so is a
  file whose YAML does not parse.

**`propose accept` takes a draft that moves a finding to another line.** A question adds lines above
the finding, so `lint` then gives another line. `accept` follows a finding by its check, its file and its
words, and says that it moved. Any other new finding is still refused.

If the baseline holds a finding that moved, `lint` fails until you run `yidam lint --bless`. A blessing
matches an entry by its line. The finding therefore loses its `note`, and its `since` starts again.
If another finding was on its new line, it can take that one's instead. Copy a `note` you want to keep before you bless.

**What to do.** Look for a file an earlier release added:

```sh
git ls-files -z .yidam | tr '\0' '\n' | grep -E ':[0-9]+$'
```

Delete each one that holds only a `yidam:` block. Then look for an open proposal that adds one:

```sh
git for-each-ref --format='%(refname:short)' refs/heads/propose/ | while read -r branch; do
  git ls-tree -r -z --name-only "$branch" -- .yidam | tr '\0' '\n' | grep -qE ':[0-9]+$' && echo "$branch"
done
```

`accept` does not refuse such a draft. Delete each branch listed and run `yidam propose` again.
