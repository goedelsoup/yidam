### `yidam-vendor-status` compares a tag by its commit

With `YIDAM_REF` set to an annotated tag, the task compared your pin with the tag object. A current
pin read as `pinned ahead of`. A bare `v0.26.0` could also be answered by `cli/v0.26.0`.

It now matches the whole name and takes the tag's commit. A name the origin does not have exits 1.
Before, it could read as unreachable and exit 0.

Re-vendor to take the new task. `yidam-vendor-update` resolved these names correctly already.
