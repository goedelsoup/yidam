### Check the branch behind a recorded elector tip

In collective repositories, `yidam lint --warn` can report `resolution-tip-unreachable`.
The recorded commit exists, but no available local or remote-tracking branch for that elector contains it.
Fetch the elector branch and compare the original record with its history.
A stale ref or a rewritten branch can explain the warning.
Preserve the original history while investigating.

Missing branches and shallow clones skip this warning.
The scope check still uses readable commits and reports unsupported introductions at Error.
