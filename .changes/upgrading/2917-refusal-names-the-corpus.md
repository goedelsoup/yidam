### A refusal inside a corpus names that corpus

**A gate run inside a corpus below the git toplevel no longer suggests `yidam init` (#2917).** Say the
corpus is in `sub/` and you run `yidam lint` there. The toplevel is still the root, and `lint` still
refuses it. The refusal now says that you are inside the corpus at `sub/`, and to pass `--root .`.
`cluster`, which has no `--root`, names `YIDAM_ROOT=.`. The `repository` row of `yidam doctor` says
the same.

`rename`, `catalog extract` and the other commands that write a commit take no root. Where the
toplevel holds no corpus, they now say on stderr that the toplevel is what they read. Stdout and exit
codes do not change.
