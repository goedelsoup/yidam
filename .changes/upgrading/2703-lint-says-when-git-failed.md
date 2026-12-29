### `lint` says when git could not be asked about a resolution or an elector branch

**Nothing to do (#2703).** Five checks read git history. A git call that failed was read as
an empty answer. They now tell a failure from an empty answer. What changes:

- `resolution-scope-unverifiable` names each resolution record git could not be asked about,
  with git's reason. Before, the record read as an uncommitted draft and both scope checks
  passed.
- `resolution-scope-unheld` reports nothing for such a record, as before.
- `elector-baseline-unmet` reports nothing for a branch git could not be asked about. Before,
  it said at Error that no record carried the declared evolution, or that the branch did not
  hold it.
- `elector-baseline-undeclared` names such a branch, with git's reason. Before, it said the
  branch held no settlement.
- `elector-holds-unadopted` reports nothing for such a branch, as before.

A directory that is no repository, or has no commit, is still reported as nothing. A
repository git reads without error gets the findings it got before.
