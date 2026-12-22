### `doctor` reports a migration that stopped partway

**`yidam doctor` has a `migration` check (#2550).** It fails on a record in `.yidam/migrations/`
that is marked `unfinished: true`, or that does not parse. The remedy says how to undo the run.

`yidam migrate` already refuses beside such a record. A CI job that runs `doctor` now fails there
too. Do nothing where every migration finished.
