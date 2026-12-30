### `yidam clone` copies only the root paths it lists

**Nothing to do unless you pass `--ref` an old commit (#2710).** `yidam clone` copied every
tracked path at the template root except the ones a list withheld. It now copies the paths a
list names, and no others.

A clone of a current release holds the same files as before. A commit with a root path this
yidam does not list is different. One example is `packages/`, which releases up to `cli/v0.14.0`
held. `yidam clone --ref cli/v0.14.0` copied it, and now leaves it behind.

The command prints `Not copied:` and the name of each such path. `yidam overlay` is unchanged.

**What to do.** For a commit that old, run the `yidam` built from that commit.
