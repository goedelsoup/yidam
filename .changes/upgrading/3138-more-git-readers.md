### More commands say when git could not be asked

**Check any script that reads `yidam phases`, `yidam replay` or `yidam lint --range` (#3138).**
More readers took a git call that failed as an empty answer. Each now says so, with git's
reason. These three now fail where they passed:

- `phases` and `replay` exit 2. Before, they printed that there was no branch or no history.
- `lint --commits --range X` exits 2 where `X` names no commit here. Before, the check passed.
  `yidam gates run --range X` still says that the range does not resolve and fails nothing.

These writes and refusals change only where a git call fails:

- `propose accept` refuses where git cannot count the commits a baseline's limit counts.
- `phase start --from`, `phase settle` and `check-diff` give git's reason and stop. Before,
  `phase settle` could choose `main` while a position could not be listed.
- `dispatch` refuses the seat with git's reason. Before, it said the seat had no branch.

In `lint`, a check that could not read reports it and the exit code does not change:

- `unrecognized-verb`, `catalog-expired`, `prose-commit-unpinned` and
  `table-declaration-invalid` report it at Warn. `decision-uncited` adds it to its finding.
- `domain-article-unverifiable` reports a genesis commit or an article git could not read.
  Before, a sealed article could read as added or deleted.
- `catalog-pin-unchecked` reports a file whose commit is here and whose content is lost.
  Before, `catalog-pin-unresolved` said the commit never held it, and failed the run.

The reports that hold more than git's answer still exit 0:

- `due` shows `?` for the `phases` and `ontology` clocks. `cycle` says `not read` under
  `in flight`, and a round keeps what the last one saw there.
- `doctor` warns on its `governance` row. `cohort` says why a repository has no series.
- `fit`, `graph`, `sangha`, `status` and `cycle --format json` print a warning on stderr.

A branch under `ma/`, `rigpa/` or `phase/` whose ref file is broken counts as a failure too.
Git leaves it out of the listing and exits 0. The message names the file to delete, and says to
look a local branch's commit up in the reflog first.

A directory that is no repository, a repository with no commit and a shallow clone read as before.
