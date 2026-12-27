### A phase in which nothing happened no longer settles

**`yidam phase settle` does not count bookkeeping as an output (#2852).** The record that
`yidam phase start` commits is no longer one. Neither is a file whose only change is a refreshed
REGEN block. A phase holding nothing else is *not ready*, and `--merge` refuses it.

| What the phase holds | Before | Now |
|---|---|---|
| Its record, or refreshed blocks | Ready | Not ready |
| A step that ran and changed no file | Ready | Ready. The drafted subject says that no file changed on the branch |
| Only steps that were skipped | Ready | Not ready |
| A file of its own | Ready | Ready |

**What to do.** Where a phase looked and found nothing, commit a question node that says so. To
drop the phase, switch to its baseline, then run `git branch -D phase/<name>`.

In `yidam phase settle --format json`, `outputs` leaves out the record and the refreshed files.
`regen.staged` still lists the files this run refreshed. The file count in the drafted subject falls
to match.
