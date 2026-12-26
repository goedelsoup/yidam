### `propose accept` says the gate passes only where `lint` does

**Two cases that read `The gate passes` now say what is wrong (#2845).** The exit code is still 0 and
the drafts are still taken.

- A draft fixed a finding the baseline holds, so its entry is stale. The run names the entry and says to
  run `yidam lint --bless`.
- The baseline's `expire_record` does not argue its `expire_after`. The run prints what `yidam lint`
  prints about it.

A draft that causes the second case is now refused, and your branch is put back.
