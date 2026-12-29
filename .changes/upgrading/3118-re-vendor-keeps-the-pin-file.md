### A re-vendor keeps what you wrote in `.yidam.toml`

**Check `.yidam.toml` if you ever wrote in it by hand (#3118).** `mise run yidam-vendor-update`
used to rewrite the whole file. It put back only a `[build] features` array written on one line. It
dropped an array over several lines, an inline `build = { … }`, and any other table or comment. It
exited 0 and said nothing. `yidam-build` could then download a release without those features.

The update now changes the pin's own five fields and keeps every other byte. If it cannot edit the
file, it stops before it changes anything and names the line.

**What to do.**

- Look for a table an earlier update dropped: `git log -p -- .yidam.toml`. Put it back by hand,
  then run `mise run yidam-build`.
- A re-vendor runs the task the repository already holds, so the next one can still drop a table.
  Before it, put `features` on one line. After it, run `git diff .yidam.toml` and restore what is
  missing. The re-vendor after that one keeps it.
- Keep `features` on one line. The build tasks still read only that form, and the update now warns
  when they would read something else.

The comment at the top of the file is no longer refreshed either. Edit it as you like.
