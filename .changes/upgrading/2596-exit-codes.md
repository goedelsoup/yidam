### A command that could not run exits 2, and a failed gate still exits 1

**A script that compares the code to exactly 1 may stop matching (#2596).** `yidam` exited 1 for a
failed gate and for any other error. Now 1 means a gate ran and the repository failed it. A config
file that does not load, a missing repository or an unreachable vault now exits 2. A usage error
always did. The table is in [the CLI reference](cli-reference.md#exit-codes).

A step that fails on any non-zero code behaves as before, and the scaffolded workflows are such
steps. Search your scripts for a comparison with 1, such as `[ $? -eq 1 ]`. Decide there whether it
means the finding or the fault.

**A hook of your own that runs `yidam` can now block a tool call.** Claude Code and Codex read exit 2
from a hook as a refusal. They let the call through on exit 1. So a hook that runs `yidam lint`
directly now blocks the call where a config does not load. End its line with an `echo` that lets the call
through. The hooks that `yidam migrate scaffold` adds end that way.

Three gates also pass less often:

- `yidam regen --check` exits 2 in a directory with no `.yidam/`. Before, it read any REGEN block
  there, and passed where it found none.
- `yidam policy check --format json` and `yidam policy test --format json` exit 1 on a failure. They
  exited 0 before, though the same command without `--format json` failed.
- `yidam gates run` exits 2 where a gate could not run, and names that gate on its own line.

`yidam intersect` still exits 1 where a binding names something that is gone. A deleted node or a
renamed class is one. A binding file that does not parse now exits 2. So `intersect check` can tell a
binding to fix from one it could not read.

In the Rust crate, `yidam::report::GateFailed` is no longer a unit struct. Code that builds it as
`GateFailed`, or matches it by value, does not compile. Test for it with
`downcast_ref::<GateFailed>().is_some()`, which works before and after.
