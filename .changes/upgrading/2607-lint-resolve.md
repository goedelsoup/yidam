### `yidam lint --resolve` merges a lint baseline left in conflict

**Two branches that each bless a finding no longer cost one of them its clock (#2607).**
Run `yidam lint --resolve` during the merge, once every other file is resolved and added. It keeps both
sides' entries, each with its own `since` and `note`. It stages nothing.
[Troubleshooting](troubleshooting.md#a-merge-conflicts-in-the-lint-baseline) shows the steps.

**Stop taking one side and running `yidam lint --bless`.** That restarted the other side's `since` and
dropped its notes. A merge you resolved that way keeps the later `since`, and nothing here repairs it.

**The error on a conflicted baseline now names this command.** It was a YAML parse error before.
