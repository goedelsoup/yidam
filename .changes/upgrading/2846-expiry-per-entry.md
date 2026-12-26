### One expired baseline entry no longer expires the others on its node

**`yidam lint` may report fewer expired entries (#2846).** Each entry in `.yidam/lint-baseline.yml` now
expires on its own `since`. Before, one expired entry also expired every newer entry of the same check
on the same node.

Where a node has fewer findings than entries, the oldest entries are the ones still owed. The newest
are reported as stale. An entry with no readable `since` counts as the newest.

`yidam lint --bless` keeps the same entries. Before, it kept the first ones in the file. A bless could
then drop an expired entry and keep a newer one, which cleared the expiry.
