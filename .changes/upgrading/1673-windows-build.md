### There is a Windows build, for Claude Desktop and the command line

**Nothing to do unless you use Windows (#1673).** Each release now carries an `.mcpb` bundle and a `.zip`
for x86-64 Windows. Both hold the keyword build, so `retrieve` there matches words only. See
[Installing on Windows](installation.md#windows) for the files, and for what does not work there.

If you built `yidam` for Windows yourself, two things changed:

- Node ids and finding paths now use `/`. Before, `lint` failed on every corpus. If you committed a
  `lint-baseline.yml` written on Windows, run `yidam lint --bless` again.
- The vault cache is now `%LOCALAPPDATA%\yidam\vault` when no other variable names one. `HOME` was used
  before. Set `YIDAM_CACHE_DIR` to keep the old place.
