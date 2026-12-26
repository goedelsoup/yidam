### A re-vendor that moves the pin back now says so

**Nothing to do (#2791).** `yidam-vendor-update` still takes any ref that `YIDAM_REF` names. It now
prints one line on stdout when the new commit does not contain the old pin. The line starts `note:`
and names both pins and their releases. The exit code stays 0.

The same line says when the task could not tell. That happens when the origin's clone lacks the old
commit.

A re-vendor runs the task the repository already holds. So the line first appears on the re-vendor
after the one that reaches this release.
