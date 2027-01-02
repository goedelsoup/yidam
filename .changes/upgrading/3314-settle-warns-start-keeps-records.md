### `phase start` keeps the record of a settled phase, and `phase settle` warns of a baseline that moved

**`yidam phase start` refuses a name that the baseline holds a record for (#3361).** Settling a phase
deletes its branch and leaves `.yidam/phases/<name>.yml` on the baseline. Starting the same name again
replaced that record, even one that a later yidam wrote.

`start` now stops with exit code 2 and makes no branch. It reads the commit the phase opens from. It
refuses whatever the file holds. That includes a later format, an unknown key, and a file it cannot read.

You are affected if you reuse phase names, for example one name for a weekly phase. Give each phase
its own name, such as `weekly-2027-01-02`. You can still reuse the name of a phase you abandoned with
`git branch -D`. It left no record on the baseline.

**`yidam phase settle` warns where the baseline has moved on since the phase branched (#3314).** The merge
then combines two trees, and nothing has checked the result. To check it, merge the baseline into the
phase and settle again.

In `--format json` the new field `baseline_ahead` counts the commits that the phase lacks. It is 0 where
the baseline has not moved. `ready` and the exit code do not change, and `--merge` refuses as before.
