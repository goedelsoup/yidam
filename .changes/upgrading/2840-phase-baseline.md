### A phase settles onto the baseline it was opened from

**`yidam phase settle` no longer settles an elector's phase onto `main` (#2840).** `yidam phase start`
now records the baseline's name, and `settle` reads it. A phase opened from `ma/<name>` settles onto
`ma/<name>`. `yidam phases` and `yidam status` compare it with that branch too.

| Repository | A phase that is already open |
|---|---|
| With no `ma/*` branch | Settles onto `main`, as before |
| With one | `settle` refuses, and asks for the baseline by name |

**What to do.** In a repository with `ma/*` branches, name the baseline of each phase already open:

```sh
yidam phase settle --baseline ma/<name>
```

`yidam phases` still compares such a phase with `main`, so one merged by hand onto `ma/<name>` reads
`active`. Delete its branch once it is merged.

The record's new key is `input.baseline`. No migration is needed. An older binary ignores the key,
and still settles onto `main`. Its `phase run` also drops the key from the record. So use this release
for the whole of a phase.

`yidam phase start --format json` prints the key under `input`.
