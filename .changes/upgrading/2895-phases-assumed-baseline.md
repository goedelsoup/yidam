### `phases` says when it assumed a phase's baseline

**`yidam phases` marks a phase it compared with `main` for want of a recorded baseline (#2895).** An
older yidam wrote no baseline into the phase record. Where the repository has `ma/*` branches,
`phase settle` refuses such a record, and `phases` said nothing. It also said nothing where the
recorded branch had been renamed or deleted.

The table now names those phases at its foot. In `yidam phases --format json`, each row with a phase
record has `baseline_assumed`, `true` or `false`. A row with no record leaves it out.

**What to do.** Read a marked row's state and commit count as measured from `main`. To settle such a
phase onto another baseline, use `yidam phase settle --baseline <branch>`.
