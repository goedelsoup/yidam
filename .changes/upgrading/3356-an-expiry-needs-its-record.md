### A baseline's `expire_after` needs a decision record, and a blessing restarts a lost clock

**Check this before you upgrade (#3356).** `.yidam/lint-baseline.yml` can set `expire_after`. Since
`cli/v0.27.0`, `yidam lint` has warned when no `expire_record` names the decision record that argues it.
That now fails the gate. This says whether your corpus is affected:

```sh
grep -E '^expire_(after|record):' .yidam/lint-baseline.yml
```

You have nothing to do if it prints no `expire_after`, or if it prints both lines. If it prints
`expire_after` alone, do these three things before you move the pin.

1. Write the record, in `.yidam/decisions/baseline-expiry.yml`. Use your own number, twice, and your own
   reason:

   ```yaml
   id: baseline-expiry
   summary: A baselined finding may stand for 40 commits that touch the corpus.
   rationale: Why this repository gives a finding that long, and no longer.
   expire_after: 40
   ```

2. Name it in `.yidam/lint-baseline.yml`, on the line after `expire_after`:

   ```yaml
   expire_after: 40
   expire_record: baseline-expiry
   ```

3. Run `yidam lint`. It prints `expire_after 40 is argued in baseline-expiry`. Commit both files.
   `lint` can also list the new record under `decision-uncited`. That is information and fails nothing.

A pin older than `cli/v0.27.0` ignores the new line, so it prints nothing about it. There, do not run
`yidam lint --bless` before you upgrade: it removes the line.

If you do not want entries to expire, delete the `expire_after` line instead.

`yidam cycle` reports the same state as blocked. `yidam propose accept` refuses a draft that causes
it. In `yidam lint --format json`, `gate.passed` is now `false` where `gate.expiry_record.state` is
`unargued`.

**`yidam lint --bless` starts the clock of an entry whose commit is gone (#3270).** An entry's `since:`
names the commit its clock counts from. After a squash or a rebase that commit can be gone. The entry
then never expired, and nothing said so. `yidam lint` now names each such entry. It does not fail on
them. `yidam lint --bless` gives each one the newest corpus commit as its `since:`, and its clock
runs from there. It does the same for an entry with no `since:`, as it did before (#2891).

- An entry whose commit is still in the history keeps its `since:`.
- In a shallow clone, `yidam lint` names none and a blessing keeps every `since:`.
- The JSON report lists them in `gate.lost_baseline_clocks`. The field is absent when there are none.

**`yidam lint --resolve` pairs a reworded finding as `yidam lint` does (#2891).** Where one node had
several findings of one check, it could keep the `since:` and `note:` of a different entry.
