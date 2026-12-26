### One expired baseline entry no longer expires the others on its node

**`yidam lint` may report fewer expired entries (#2846).** Each entry in `.yidam/lint-baseline.yml` now
expires on its own `since`. Before, one expired entry also expired every newer entry of the same check
on the same node.

A finding takes the entry whose `detail` quotes it. If none does, it takes the oldest entry left on
its node. So repairing the finding whose entry expired clears the expiry.

`yidam lint --bless` pairs them the same way. Each finding keeps its own `since` and `note`. Before, it
went by the order of the file, and could give them to another finding on the node.

In `--format json`, `in_baseline` is now true for the finding the baseline quotes. Where a node had a
new finding and a baselined one, it could be true for the new one.
