### A command keeps its exit code where nobody reads stderr

**A closed stderr no longer makes a command exit 101 (#2944).** `yidam lint` writes its verdict there
in lines of its own. With the other end of the pipe closed, `lint` exited 101 and not 1.
`lint --warn` exited 101 and not 0. Now a line that cannot be written is dropped, and the command goes on.

The same holds for the other commands that write lines of their own on stderr. `run`, `regen`, `embed`,
`tonpa` and the `vault` commands are some.

`yidam export --format llms` with no `--out` exited 2 there, after it wrote the whole pack to stdout.
It now exits 0 (#2984).

A closed stdout is a different matter, and has not changed.
