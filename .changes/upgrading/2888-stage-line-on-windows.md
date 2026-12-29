### The `stage:` line of `rename` and `migrate` works in every Windows shell

**This affects anyone who runs `yidam rename` or `yidam migrate` on Windows (#2888).** Both print a
`stage: git add -A …` line to run before the commit. It put single quotes around a path that
holds a space. `cmd` does not read those as quotes.

On Windows the line now uses double quotes. `cmd`, PowerShell and Git Bash all read those.

No single quoting of some characters works in all three. They are `%`, `$`, `!`, a backtick and a
curly double quote. A path that holds one is left out of the command. It is printed on a line of its
own, below a note. Quote it for your own shell and stage it with `git add -A`.

**What to do.** Nothing on macOS or Linux, where the line is unchanged. `--format json` is unchanged
on every platform.
