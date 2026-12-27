### `phases` says when it assumed a phase's baseline

**`yidam phases` marks a phase it compared with `main` for want of a recorded baseline (#2895).** An
older yidam wrote no baseline into the phase record. Where the repository has `ma/*` branches,
`phase settle` refuses such a record, and `phases` said nothing. It also said nothing where the
recorded branch had been renamed or deleted.

The table now names those phases at its foot while they are in flight. In
`yidam phases --format json`, a `phase/*` row with a phase record has `baseline_assumed`, `true` or
`false`, settled or not. Every other row leaves it out. With no local `main` or `master`, it is
there only where the record names a position that is here.

**What to do.** Read a marked row's state and commit count as measured from `main`. Where
`yidam phase settle` asks for the baseline, name it with `--baseline <branch>`.
