### `cluster land` keeps a receipt that a later yidam landed

A cluster step reads the receipt at its pin. A later yidam could land the same step while the pod ran.
An older `yidam cluster land` then replaced that receipt with its own.

It now stops with exit code 2, and the branch stays as it is. For a step that proposes, the branch is
its `propose/*` branch. The message gives the format found and the format this release reads. It also
names the release to install, where `.yidam.toml` names a later one.

You have nothing to change. The receipt format is still 3.
