### `cohort` says when git could not be asked about a repository

**Nothing to do (#3107).** `yidam cohort` read a git call that failed as an empty answer.
Nothing changes for a repository git reads. What changes where a git call fails:

- A repository whose history git cannot read is listed as skipped, with git's reason. Before,
  the reason said it had no commits. Or it was surveyed, with an authored count of 0.
- `phase-branch-deleted` and `vendored-prelude-unedited` report such a member as not read. Before,
  the rule was held, or never had an occasion.
- A member that was not read is in no other count of the norm.

The JSON report gains two fields. Each of `norms` has `unread`, a count of the members git could
not be asked about. A reading has `unread`, git's reason, only where git failed. Its verdict is
then `unmeasurable`. The report names no path in a reason unless `--paths` is given.
