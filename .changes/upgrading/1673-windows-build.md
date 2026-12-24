### There is a Windows build, for Claude Desktop and the command line

**Nothing to do unless you use Windows (#1673).** Each release now carries an `.mcpb` bundle and a `.zip`
for x86-64 Windows. Both hold the keyword build, so `retrieve` there matches words only. See
[Installing on Windows](installation.md#windows) for the files, and for what does not work there.

**On every system, a path you declare must use `/`.** A backslash, or a drive such as `C:`, is now an error
in these places:

- a capability's `reads`, `writes` and `stamps_input_commit`
- a pinned `file` location in the catalog, and a table's
- a source pack's `transforms/` and `fixtures/` paths
- a `file:` vault URL inside the repository

On macOS and Linux such a path named nothing. On Windows it could name a place outside the corpus. Write
`/` instead. `.yidam/private-paths` has the same rule, and the `vault push` note (#2666) covers it.

If you built `yidam` for Windows yourself, two things changed:

- Node ids and finding paths now use `/`. Before, `lint` failed on every corpus. If you committed a
  `lint-baseline.yml` written on Windows, run `yidam lint --bless` again.
- The vault cache is now `%LOCALAPPDATA%\yidam\vault` when no other variable names one. `HOME` was used
  before. Set `YIDAM_CACHE_DIR` to keep the old place.
