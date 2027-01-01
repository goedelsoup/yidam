### Resolution tips must name an elector and a commit

In collective repositories, `yidam lint` now treats malformed `tips:` entries as `resolution-elector-unregistered` errors.
Write each pending entry as `ma/<elector>@<hash>` with exactly one `@`.
Use the registered branch and the full commit ID or a unique hexadecimal abbreviation of at least four digits.
A bare hash, another branch or a moving ref cannot supply a node or edge.

For a settled resolution, check the settlement commit message for the tip the elector held at the time.
If you can verify that tip, correct `tips:` in the current record and commit the correction separately.
This clears the registration error without rewriting history.
The historical audit still reads the original record, so its `resolution-scope-unverifiable` warning remains.

If you cannot recover the tip, leave the record intact.
Review every finding before running `yidam lint --bless`, which accepts all current errors.
Review and commit the change to `.yidam/lint-baseline.yml` to keep the known error from blocking CI.

Run `yidam lint --warn` to review historical scope warnings.
Fetching missing commits can restore evidence for a valid tip.
