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

The lines that could not be written are lost. Some commands print lines of their own on stderr, as
`yidam lint` does with findings. Those keep their exit code too (#2944).

A stderr that is open and full is another matter. `yidam serve --mcp` over stdio still waits for
someone to read it.

**What to do.** Nothing.
