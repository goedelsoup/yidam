### `yidam rename` and `yidam migrate` stage nothing

**Run the `stage:` line they print before you commit (#2847).** Both used to stage the move of a node
and leave the rewritten links unstaged. A `git commit` under the subject they print then recorded
broken links. Now the index is left as it was, and the report prints the `git add` that stages the
whole change:

```
stage: git add -A .yidam/corpus/concept/changed.yml .yidam/corpus/concept/example.yml …
commit: migrate: concept/example.yml → concept/changed.yml (1 inbound link(s) rewritten)
```

- **A script that runs `rename` and then `git commit`** has to stage first. Without that, git answers
  that there is nothing to commit. One that runs `git add -A` needs no change.
- **`git commit -a` is not enough.** It leaves out a file git does not track yet, which a moved node
  now is.
- **`--format json` lists the paths of the `stage:` line under `to_stage` (#2898).** Run
  `git -C <root> --literal-pathspecs add -A -- <paths>`. It omits a path git ignores and does not say
  so. Only the text report lists those.
- **If `to_stage` is empty, do not run `git add`.** With no paths, that command stages every change in
  the repository. The array is empty where nothing was written, where git ignores all that was, and
  outside a git repository.

`git log --follow` finds a moved node's history where the two versions are at least 50% alike. A
short node can fall below that. So can one whose links are mostly to its own class, when the class is
renamed. Yidam's own ages do not depend on it.
