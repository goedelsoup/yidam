### Drafts for a corpus in a subdirectory land in that corpus

**Three commands wrote to the wrong place for a corpus in a subdirectory (#2951).** They are
`propose` over `serve --mcp --root sub`, `yidam import --root sub`, and
`yidam source --root sub import`. The branch held the drafted files at the top of the git
repository, outside the corpus. The report named them as if they were in it. They now land in the
corpus the command was given. A corpus at the top of its repository is not affected.

**What to do.** If you ran one of them on such a corpus, look at its open `propose/*` branches before
you merge one. `git diff --stat main...<branch>` shows a path that starts with `.yidam/` in place of
`sub/.yidam/`. Delete that branch and run the command again. If one is already merged, move or remove
the files it added at the top.
