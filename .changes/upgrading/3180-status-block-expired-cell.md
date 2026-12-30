### The README `status` block no longer counts expired sources

**Run `yidam regen status` once if your README holds `· N expired`, and commit the result
(#3180).** `yidam regen --check` reports that block stale until you do. A README without the cell
does not change.

**What was wrong.** The count depends on today's date, so a committed block could go stale on a later
day. A source with no `retrieved:` is dated by the last commit to touch its file. A squash merge
gives the same files a new date. So a pull request could pass, and `main` could then fail with
`README.md (status)`.

**Where the count is now.** `yidam status` still prints it. The report field
`status: catalog_expired` is unchanged. `yidam doctor`, `yidam due` and `lint`'s `catalog-expired`
still report expired sources.
