### `tonpa` replaces a fetched dependency's copy whole

**`yidam tonpa install`, `update` and `add` now replace a fetched dependency's directory only after the new bundle reads (#1982, #1983).**

Before, they unpacked the fetched bytes over `.yidam/tonpa/<name>/` as they read them.
Bytes that were not a bundle still replaced the cached `bundle.yiz`, and `tonpa verify` then failed.
A file the new bundle no longer carried stayed, and the lock's `nodes` counted it.
Now the bundle is unpacked into `.yidam/tonpa/.swap/` and moved into place once it has read whole.
A failed fetch leaves the installed copy as it was.

**What changes for you: `tonpa update` removes what the new bundle lacks.**
Everything under `.yidam/tonpa/<name>/` is replaced, including anything you wrote there by hand.
A node its producer removed is gone after the next `update`, and `nodes` drops to match.
Pinned path dependencies were already replaced this way.
