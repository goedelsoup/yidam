### A report over no corpus says so on stderr

**A command that read no corpus now prints a note (#2828).** With no `--root` and no `YIDAM_ROOT`,
the root is still the git toplevel. Say the corpus is in `sub/` and you run `yidam status` there.
It printed 0 nodes and exited 0, and nothing said why. It still does, and stderr now has:

```text
note: /repo has no .yidam/ directory. With no `--root`, that is where yidam looks for the corpus.
      The working directory is inside the corpus at /repo/sub. Pass `--root .` to read it.
```

Stdout and exit codes do not change. A script that requires an empty stderr should name its corpus.
A corpus at the top of its repository gets no note.
