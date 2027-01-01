### Scope checks follow renamed link targets

In collective repositories, `yidam lint` now recognizes incoming links repaired when Git detects a corpus node rename.
Each merge parent supplies its own paths.
A new relationship still needs a participating tip that holds the edge and both endpoints.

Run `yidam lint --warn` and review changed `resolution-scope-unheld` findings.
Use `git show -m -M <commit>` to inspect the moves Git detected against each parent.
Preserve the original settlement records.
