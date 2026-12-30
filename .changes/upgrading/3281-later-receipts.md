### `run` stops on a receipt that a later yidam wrote

A step's receipt, `.yidam/runs/<step>.yml`, holds a format number. An older yidam did not check for a
later one. It called the step fresh, or ran it again and wrote the receipt back in its own format.

Now `yidam run` stops with exit code 2 before any step runs, and leaves the receipt as it is. These
stop the same way: `yidam run --dry-run`, `yidam phase run`, `yidam cluster admit` and
`yidam cluster step`. The message gives the format found and the format this release reads. It also
names the release to install, where `.yidam.toml` names a later one.

`yidam doctor` warns about the receipt. `yidam cycle` says that the manifest's steps were not read.

**Upgrade together.** Once somebody's release writes a later format, an older one cannot run those
steps. Everyone else has to upgrade first. The receipt format is still 3, so nothing stops today.
