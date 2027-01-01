### Scope checks follow renamed link targets

In collective repositories, `yidam lint` now recognizes incoming links repaired when Git detects a corpus node rename.
Each merge parent supplies its own paths.
If any parent held both targets, lint treats them as distinct.
An unchanged link stays inherited even if the rename resolves a previously dangling target.
A new relationship still needs a participating tip that holds the edge and both endpoints.

Git infers renames from file similarity.
Shared templates can make unrelated nodes look like a rename, hiding a replacement and its retargeted links.
Review both versions when the subject changes, even if lint reports no finding.

Run `yidam lint --warn` and review changed `resolution-scope-unheld` findings.
Use `git show -m -M <commit>` to inspect the moves Git detected against each parent.
Preserve the original settlement records.
