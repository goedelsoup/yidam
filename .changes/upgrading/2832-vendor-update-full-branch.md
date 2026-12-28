### `yidam-vendor-update` takes a branch given in full

**Nothing to do (#2832).** `YIDAM_REF=refs/heads/<name>` failed unless `<name>` was the origin's
default branch. The update now takes it, and takes `heads/<name>` too. `yidam-vendor-status` reads
both the same way.

A re-vendor runs the task the repository already holds. Until the next one, give the bare name.
