### `yidam doctor` reports a workflow that calls a removed command

A new `workflows` check reads `.github/workflows/`.
It warns on a command or flag this binary does not have, with the file and line.
It changes nothing, so `--strict` is what turns the warning into a failure.
A re-vendor never rewrote `index.yml`, `release.yml` or `watch.yml`.
An `index.yml` installed before `cli/v0.32.0` still calls `yidam index-build`.
The `cli/v0.33.0` notes did not say to change it to `yidam index build`.
