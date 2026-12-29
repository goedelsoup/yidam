### `backfill` skips merges git named, bot bumps and the commit that began the corpus

**Nothing to do (#3113).** `yidam backfill` and `overlay --backfill` wrote a record for every
commit whose verb was not operational. On a history with no vocabulary that was nearly every
commit. Four kinds now get none:

- An operational verb wearing a scope. `fix(cli):` was recorded while `fix:` was skipped.
- A merge whose subject git wrote. A merge a person named is still read.
- A commit by an author whose name ends in `[bot]`, under a verb outside the vocabulary.
- The `genesis:` or `overlay:` commit, which bootstrap already records.

Each skipped commit is printed with its reason, and the closing line counts them. Records
already written stay. Delete by hand any you do not want.
