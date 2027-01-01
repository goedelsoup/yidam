### Commit the resolution record with the synthesis

For collective repositories, stage the corpus changes and `.yidam/sangha/resolutions/<evolution>.md` in one `resolve:` commit.
Update steps 6 and 7 of your local sangha protocol if they still separate those commits.

Run `yidam lint --warn` to review earlier settlements.
Lint can pair an unrecorded `resolve:` with a unique direct child that only adds its record.
The parent supplies the corpus changes, and the original record supplies the tips and open questions.
This can reveal earlier `resolution-scope-unheld` findings.

A corpus-changing `resolve:` without a clear match produces `resolution-scope-unverifiable`.
Inspect the named commit and its children in a full clone. Preserve the original history.
