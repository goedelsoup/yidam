### The `stage:` line widens for more earlier changes

`yidam rename` and `yidam migrate` print a `stage:` line, and list the same paths under `to_stage` in JSON.
That line becomes `git add -A .yidam` where an earlier change was never staged. It used to notice one only
where a tracked file was missing from the disk. Staging the files it named could then commit a broken link.

It now also widens where both of these hold:

- A file that the line names already had unstaged edits before the command ran.
- Another file under `.yidam/` has an unstaged edit, or is one git does not track.

Your own unstaged edit looks the same as an earlier command's. So the line can now be wide where it was
narrow before. The wide line stages everything under `.yidam/`, so read `git status` before you run it.
To keep it narrow, commit your edits before you run the command.

The line no longer widens for these tracked files, which are not missing:

- A symbolic link that points nowhere.
- A file whose name is not UTF-8.
- A file that a sparse checkout leaves out.

No file needs a change.
