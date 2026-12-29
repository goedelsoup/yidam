### `PRACTICE.md` names the commit it reads through, and no merge button makes it stale

**Run `yidam regen practice` once and commit the result (#3111).** A `PRACTICE.md` written by an
older yidam names no commit, so `yidam regen --check` reports it stale until you do. Nothing else
in the repository changes, and no migration is needed.

**What was wrong.** The table samples commits and names each by id. GitHub's *Rebase and merge*
and *Squash and merge* give a pull request's commits new ids. A rebase also drops an empty commit.
So a table that sampled a pull request's own commit was stale the moment it landed. The pull
request was green, and the push to `main` failed with `PRACTICE.md (practice)`.

**What the table reads now.** The block gains one line, `Read through commit …`, under the table.

- On the base branch the table reads through the parents of the commit that carries it, as before.
- On any other branch it reads through the commit where the branch left the base branch. A pull
  request's commits become points after they land, when the next `yidam regen` runs.
- The base branch is `origin/HEAD`. Without one it is the first of `origin/main`, `origin/master`,
  `main` and `master`. A clone with none of them writes the table as on the base branch.

**What the gate checks now.** Both `yidam regen --check` and `yidam doctor` regenerate the table
through the commit the block names, and compare. A table that is behind is no longer stale. A table edited
by hand still is. So is one that names a commit the history no longer holds. The gate then prints
the cause: a rebase merge, a squash merge or a force-push.

**The table is no longer forced forward.** Nothing fails while `PRACTICE.md` lags the history.
Every writer still refreshes it with the other blocks: `yidam regen`, with `--commit` or `--fold`,
and `yidam run`. On the base branch they write the table they always wrote.

**Your merge button.** A pull request whose block was written with the base branch fetched is safe
under all three buttons. [`PHASES.md`](../yidam/prelude/PHASES.md) still asks for *Create a merge
commit*, for the reasons it gives about phases.
