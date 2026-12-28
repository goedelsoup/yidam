### `yidam-vendor-status` no longer calls a diverged ref newer

**Nothing to do (#2857).** The task said a ref was `newer than the pin` whenever your pin did not
contain it. It now says so only when the ref contains your pin.

A ref on another line of history reads `has diverged from the pin`. An origin that does not hold your
pin reads `cannot compare`. That run no longer prints a count of changed prelude files, which was
always 0.

The command it suggests now carries `YIDAM_REF` when you set it. Without it, the update takes the
newest release instead. The exit code stays 0.

Re-vendor to take the new task.
