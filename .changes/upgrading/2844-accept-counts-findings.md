### `propose accept` refuses a second finding on a node that already had one

**`yidam propose accept` may refuse a draft it took before (#2844).** It now counts findings by check and
node, as `yidam lint` does. Say a node has one baselined dangling edge, and a draft adds a second. That
draft turned a passing gate red, and was taken. Now your branch is put back.

It also refuses a draft that removes a finding's entry from the baseline, or that makes a warning an
error. A warning that aged into an error is still taken.

Where the gate is red, the message now reads `The gate is red on N finding(s) these drafts did not
bring`. It read `The gate is still red on N finding(s) reported before these drafts`. `N` counts each
finding, where it counted each check and node once.
