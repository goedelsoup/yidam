### A command that could not run exits 2, and a failed gate still exits 1

**A script that compares the code to exactly 1 may stop matching (#2596).** `yidam` exited 1 for a
failed gate and for any other error. Now 1 means a gate ran and the repository failed it. A config
file that does not load, a missing repository or an unreachable vault now exits 2. A usage error
always did. The table is in [the CLI reference](cli-reference.md#exit-codes).

A step that fails on any non-zero code behaves as before, and the scaffolded workflows are such
steps. Search your scripts for a comparison with 1, such as `[ $? -eq 1 ]`. Decide there whether it
means the finding or the fault.

Three gates also pass less often:

- `yidam regen --check` exits 2 in a directory with no `.yidam/`. It passed there before.
- `yidam policy check --format json` and `yidam policy test --format json` exit 1 on a failure. They
  exited 0 before, though the same command without `--format json` failed.
- `yidam gates run` exits 2 where a gate could not run, and names that gate on its own line.
