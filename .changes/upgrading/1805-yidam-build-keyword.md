### `yidam-build` picks the Linux build your glibc can load

**`mise run yidam-build` now reads the host's glibc, as `install.sh` does (#1805).**

Before, it fetched the default Linux build on every glibc.
That binary needs glibc 2.39, so on older hosts it installed and then failed to start.
On glibc 2.35 to 2.38 the task now fetches the `-keyword` asset, and says so.
Below glibc 2.35 it skips the download and builds from source.
On glibc 2.39 or newer, on macOS, and on a host that is not glibc, nothing changes.
A repository whose `[build] features` requires `vector-read` still declines the keyword build and compiles.
Re-run `mise run yidam-vendor-update` to take the new task file.
Homebrew, mise's `github:` backend and binstall still need glibc 2.39.
