### `yidam vendor status` reports the pin, and the mise task runs it

**This affects anyone who runs `mise run yidam-vendor-status`.** The report is now a command,
`yidam vendor status`. It takes `--ref`, `--root` and `--format json`. The task runs it when the
binary you pinned has it. With an older binary, or none, the task runs the shell it always had.

The words of the report have not changed. Four things around it have:

- `.yidam.toml` is read as TOML. A single-quoted string, a tab, or an inline table is now read.
  The shell read each of those as empty.
- A file that is not TOML is refused, and the message names the line.
- A missing `.yidam.toml`, or a ref the origin does not have, exits 2. The shell exits 1.
- The report is printed at the end. The shell prints its first lines before it asks the origin.

The shell is fixed too. A comment after a value in `.yidam.toml` became part of the value. So did
the carriage return of a CRLF file. Both now read correctly in every vendoring and build task.

**What to do.** Re-vendor to take the new task. A script that tests for exit 1 from
`yidam-vendor-status` should test for any nonzero exit.
