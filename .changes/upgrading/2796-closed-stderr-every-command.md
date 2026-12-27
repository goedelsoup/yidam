### A closed stderr no longer stops `yidam` from starting

**`yidam` starts, and exits with the code it owes, when its stderr is closed (#2796).** A supervisor
that closes the pipe it started `yidam` on makes every write to stderr fail. `yidam` used to panic
on that.

| With stderr closed | Before | Now |
|---|---|---|
| `yidam serve --mcp` over stdio | Exits 101 before it reads a message | Serves |
| `yidam serve --lsp`, where the pin is shadowed | Exits 101 | Serves |
| Any other command, where the pin is shadowed | Exits 101 | Starts |
| A command that could not run | Exits 101 | Exits 2 |
| A command or a flag that `yidam` does not know | Exits 101 | Exits 2 |

The lines that could not be written are lost. A command that prints lines of its own on stderr, such
as `yidam lint` with findings, can still exit 101.

A stderr that is open and full is another matter. `yidam serve --mcp` over stdio still waits for
someone to read it.

**What to do.** Nothing.
