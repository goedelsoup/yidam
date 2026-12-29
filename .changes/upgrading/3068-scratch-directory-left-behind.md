### A scratch directory that could not be removed is named on stderr

**Nothing to do (#3068).** `yidam run`, `yidam serve --bundle` and the `yidam cluster` commands
work in a scratch directory and remove it. When the removal failed, nothing said so.

A warning now names the directory and the reason. The command's answer and exit code are the same.
Delete the directory by hand.

`cluster land` and `cluster admit` no longer start `git maintenance` in the background. It could
write into the scratch clone while the clone was being removed.
