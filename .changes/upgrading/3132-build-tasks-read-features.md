### The build tasks read every spelling of `[build] features`

**Check how `.yidam.toml` declares `features` (#3132).** `yidam-build`, `yidam-build-source` and
`worktree-setup` read `[build] features` one line at a time. They took these for no declaration:

- an array over several lines
- `build = { features = ["a"] }`
- `build.features = ["a"]`

`yidam-build` then downloaded a release without those features and said nothing. The tasks also
read `['a']` with its quotes, and read a `features` list in any other table as this one.

They now read the file as TOML. A task that cannot read the list stops and names the line. It
builds and downloads nothing.

**What to do.** After the re-vendor, run `mise run yidam-build`, then `yidam --version`. The
version line lists the features the binary has.

- If your list was one of the spellings above, `yidam-build` now compiles where the release lacks a
  feature. That takes longer than a download.
- If you relied on a `features` list in another table, move it to `[build]`. It is no longer read,
  so `yidam-build` would download a release without those features and say nothing.
- If a task stops on the list, write each feature as a plain string: `features = ["a", "b"]`.
