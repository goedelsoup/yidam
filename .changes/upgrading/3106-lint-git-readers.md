### `lint` says when git could not be asked for the rest of what it reads

**Nothing to do (#3106).** More checks read a git call that failed as an empty answer. An
empty answer is what a clean corpus gives. A blob that a partial clone cannot fetch is one
such call. So is a repository git refuses to open. Each check now names what was not read,
with git's reason. What changes, only where a git call fails:

- `resolution-scope-unverifiable` names a record whose nodes git could not read. Before, both
  scope checks passed.
- `resolution-deliberation-unrecorded` says it could not tell whether the protocol had asked
  for the rounds. Before, it said that nothing had asked. It stays at Warn.
- `resolution-independence-mismatch` says the registry was not read at a record's tips. Before,
  it said a tip named no commit in this clone, or said nothing.
- `elector-receipt-disagrees` names a seat whose receipts were not read. Before, it passed.
- `elector-commitments-absent` names a seat whose commitments were not read. Before, the
  commitments checks passed, or said the file was absent.
- `elector-signature-unverified` says at Warn that branches could not be listed. Before, it
  passed.
- `elector-baseline-undeclared` names each seat where branches, the base branch or a
  settlement could not be read. Before, it passed, or compared with a partial record.
- `orphan-in` says it could not date an orphan. Before, it gave a wrong date or none.
- `lint` prints a warning when it could not hold the baseline to `expire_after`. The exit code
  is as before.
- `lint --bless` and `lint --init-baseline` write no baseline when git could not date its entries.

A directory that is no repository, or has no commit, is still reported as nothing. A
repository git reads without error gets the findings it got before.
