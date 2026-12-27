### A command keeps its exit code where nobody reads stderr

**A closed stderr no longer makes a command exit 101 (#2944).** `yidam lint` writes its verdict there
in lines of its own. With the other end of the pipe closed, `lint` exited 101 and not 1.
`lint --warn` exited 101 and not 0. Now a line that cannot be written is dropped, and the command goes on.

The same holds for the other commands that write lines of their own on stderr. `run`, `regen`, `embed`,
`tonpa` and the `vault` commands are some.

**One command is still affected (#2984).** `yidam export --format llms` with no `--out` writes its summary
on stderr. With stderr closed it writes the whole pack to stdout, and then exits 2.

A closed stdout is a different matter, and has not changed.
