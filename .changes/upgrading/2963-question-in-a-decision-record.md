### `propose` asks about a decision record again, and closes the question

**A finding on a decision record gets a question, and the question is closed (#2963).** The file is a
`.yml` in `.yidam/decisions/`. In `cli/v0.37.0` the finding was listed as skipped. Before that a
question was written there, and nothing removed it.

- **An open question from an earlier release is closed.** `propose` drafts a `close:` once its finding
  no longer fails the gate. Expect one on the first run if a record still holds such a question.
- **Another finding of that check in the file is asked about** once the first is fixed.
- **Only the question changes.** A record you edited stays, and so does a `yidam:` block you wrote in.
  The run lists each with the reason.
- **`yidam cluster land --drafts` lands such a draft.** It refuses one that changes anything else in the
  file. Upgrade the lander with the server, since an older one refuses every draft on a decision record.

**What to do.** Nothing. To keep a question out of a record, name the record and the finding under
`declines:`, as for a node.
